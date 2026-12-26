import { test, expect, type APIRequestContext, type Page } from '@playwright/test';
import { SEED, api, login, settled } from './helpers';
import { sql } from './db';

/**
 * Working time and task timer as one flow (specs/012) in the browser:
 * switching from the header with undo, the gapless start, one clock per
 * recording mode, the attendance day from entries, the settings.
 */

const MIN = 60_000;
const MIRA = { email: 'mira@example.com', password: 'password123' };
type Entry = { id: string; startedAt: number; durationSec: number };

async function timer(request: APIRequestContext) {
	return (await api(request, 'timer.get')).data.timer;
}

/** Stops a timer left by another test and deletes what it booked. */
async function idle(request: APIRequestContext) {
	const t = await timer(request);
	if (!t) return;
	const stopped = await api(request, 'timer.stop', { version: t.version });
	for (const e of (stopped.data?.entries ?? []) as Entry[]) {
		await api(request, 'entries.delete', { id: e.id });
	}
}

async function fresh(page: Page) {
	await page.reload();
	await settled(page);
}

test.describe('Working time (specs/012)', () => {
	test('picking another project while the timer runs switches without a gap; undo takes it back', async ({
		page
	}) => {
		await login(page, SEED.member);
		await idle(page.request);
		const start = Date.now() - 10 * MIN;
		await api(page.request, 'timer.start', {
			projectId: 'p-7211',
			description: 'Vor dem Wechsel',
			startedAt: start
		});
		await fresh(page);
		await expect(page.locator('.sw')).toHaveClass(/running/);

		await page.getByTestId('stopwatch-project').click();
		await page.getByTestId('project-option').filter({ hasText: 'Cache Optimization' }).click();
		const toast = page.locator('[data-sonner-toast]').filter({ hasText: 'Gewechselt zu' });
		await expect(toast).toContainText('Cache Optimization');
		await expect(toast).toContainText('MES-Anbindung Phase 2');

		const after = await timer(page.request);
		expect(after.projectId).toBe('p-6510');
		const [booked] = await sql(
			`select id, started_at, duration_sec from time_entries
			 where user_id = 'u-kai' and description = 'Vor dem Wechsel'`
		);
		expect(Number(booked.started_at) + booked.duration_sec * 1000).toBe(after.startedAt);

		await toast.getByRole('button', { name: 'Rückgängig' }).click();
		await expect(
			page.locator('[data-sonner-toast]').filter({ hasText: 'Rückgängig gemacht' })
		).toBeVisible();
		const restored = await timer(page.request);
		expect(restored).toMatchObject({ projectId: 'p-7211', startedAt: start });
		expect(await sql(`select id from time_entries where id = $1`, [booked.id])).toHaveLength(0);
		await idle(page.request);
	});

	test('"ab HH:MM" starts where the last entry of today ended', async ({ page }) => {
		await login(page, SEED.member);
		await idle(page.request);
		// Later than any entry another test left today.
		const end = Date.now() - 20_000;
		const created = await api(page.request, 'entries.create', {
			projectId: 'p-7211',
			startedAt: end - 30 * MIN,
			durationSec: 30 * 60,
			description: 'Bis eben'
		});
		await fresh(page);
		await page.getByTestId('stopwatch-project').click();
		await page.getByTestId('project-option').filter({ hasText: 'MES-Anbindung Phase 2' }).click();
		// Other tests may have left a later entry today: the offer is the latest end.
		const [{ latest }] = (await sql(
			`select max(started_at + duration_sec * 1000) as latest from time_entries
			 where user_id = 'u-kai' and started_at + duration_sec * 1000 <= $1`,
			[Date.now()]
		)) as { latest: string }[];
		const expected = Number(latest);
		expect(expected).toBeGreaterThanOrEqual(end);
		const from = page.getByTestId('timer-play-last-end');
		const hhmm = new Date(expected).toTimeString().slice(0, 5);
		await expect(from).toHaveText(`ab ${hhmm}`);
		await from.click();
		await expect(page.locator('.sw')).toHaveClass(/running/);
		expect((await timer(page.request)).startedAt).toBe(expected);

		await idle(page.request);
		await api(page.request, 'entries.delete', { id: created.data.id });
	});

	test('entries mode: no Stempeluhr, the day and the sidebar count the entries', async ({
		page
	}) => {
		await login(page, SEED.member);
		await expect(page.getByTestId('day-summary')).toHaveAttribute('data-mode', 'entries');
		await expect(page.getByTestId('presence-clock')).toHaveCount(0);
		await expect(page.locator('.sw')).toBeVisible();

		await page.goto('/attendance');
		const today = page.getByTestId('attendance-today');
		await expect(today).toHaveAttribute('data-mode', 'entries');
		await expect(page.getByTestId('today-source')).toContainText('aus Zeiteinträgen');
		await expect(page.getByTestId('today-source')).toContainText('Modell Entwicklung');
		await expect(today.getByRole('button', { name: 'Einstempeln' })).toHaveCount(0);
	});

	test('clock mode: the Stempeluhr in the header; a task inside it ends with the clock-out', async ({
		page
	}) => {
		await login(page, SEED.clock);
		await idle(page.request);
		const open = (await sql(
			`select id from attendance_records where user_id = 'u-finn' and clocked_out is null`
		)) as { id: string }[];
		for (const r of open) await api(page.request, 'attendance.clockOut', { id: r.id });
		await fresh(page);

		const clock = page.getByTestId('presence-clock');
		await expect(clock).toBeVisible();
		await expect(page.locator('.sw')).toHaveCount(0);
		await expect(page.getByTestId('day-summary')).toHaveAttribute('data-mode', 'clock');

		await page.getByTestId('presence-clock-in').click();
		await expect(clock).toHaveAttribute('data-status', 'working');

		await page.getByTestId('presence-menu').click();
		await page.getByTestId('presence-task-start').click();
		await page.locator('#timer-project').click();
		await page.getByTestId('project-option').filter({ hasText: 'Recycling-Disposition' }).click();
		await page.getByTestId('timer-dialog-submit').click();
		await expect(page.getByTestId('timer-dialog')).toHaveCount(0);
		await expect(page.getByTestId('presence-task')).toContainText('Recycling-Disposition');

		await page.waitForTimeout(1_200);
		await page.getByTestId('presence-clock-out').click();
		await expect(
			page.locator('[data-sonner-toast]').filter({ hasText: 'Aufgabe mit dem Ausstempeln gebucht' })
		).toBeVisible();
		await expect(page.getByTestId('presence-task')).toHaveCount(0);
		expect(await timer(page.request)).toBeNull();
		await sql(
			`delete from time_entries where user_id = 'u-finn' and project_id = 'p-6890' and started_at > $1`,
			[Date.now() - 10 * MIN]
		);
	});

	test('admins set models and modes; the member gets the other clock; a member’s days read-only', async ({
		page,
		browser
	}) => {
		await login(page, SEED.orgadmin);
		await page.goto('/settings/worktime');
		await settled(page);
		const card = page.getByTestId('recording-settings');
		await expect(card.getByTestId('model-row').filter({ hasText: 'Werkstatt' })).toBeVisible();

		await card.getByTestId('model-create').click();
		await page.locator('#model-name').fill('Montage');
		await page.locator('#model-hours').fill('36');
		await page.getByTestId('model-save').click();
		await expect(card.getByTestId('model-row').filter({ hasText: 'Montage' })).toBeVisible();

		// Mira records with the Stempeluhr from today.
		await page.goto('/settings/users');
		await settled(page);
		const row = page.getByTestId('member-mira@example.com');
		const dialog = page.getByTestId('recording-dialog');
		// A click before hydration goes nowhere: retry until the dialog is open.
		await expect(async () => {
			await row.getByTestId('recording-member').click();
			await expect(dialog).toBeVisible({ timeout: 2_000 });
		}).toPass({ timeout: 15_000 });
		await page.locator('#recording-mode').click();
		await page.getByRole('option', { name: 'Stempeluhr' }).click();
		await page.getByTestId('recording-save').click();
		await expect(dialog.getByText('kein Modell · Stempeluhr')).toBeVisible();
		await page.keyboard.press('Escape');
		await expect(row.getByTestId('recording-member')).toContainText('Stempeluhr');

		const miraContext = await browser.newContext({ locale: 'de-DE' });
		const mira = await miraContext.newPage();
		await login(mira, MIRA);
		await expect(mira.getByTestId('presence-clock')).toBeVisible();
		await miraContext.close();

		// A member's days, read-only.
		await page.goto('/attendance?user=u-kai');
		await expect(page.getByTestId('attendance-readonly')).toBeVisible();
		await expect(page.getByTestId('attendance-member')).toContainText('Kai');

		// Clean up: Mira's row and the model.
		const rows = (await api(page.request, 'worktime.recording.get', { userId: 'u-mira' })).data
			.person as { id: string }[];
		// Seed rows are `wa-u-<name>`; the dialog's rows get other `wa-` IDs.
		for (const r of rows.filter((r) => !r.id.startsWith('wa-u-'))) {
			await api(page.request, 'worktime.recording.deletePerson', { id: r.id });
		}
		const models = (await api(page.request, 'worktime.models.list')).data as {
			id: string;
			name: string;
		}[];
		const montage = models.find((m) => m.name === 'Montage');
		if (montage) await api(page.request, 'worktime.models.delete', { id: montage.id });
	});
});
