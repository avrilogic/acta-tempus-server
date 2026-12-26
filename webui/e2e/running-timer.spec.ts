import { test, expect, type APIRequestContext } from '@playwright/test';
import { SEED, api, login, openNewEntryDialog, settled } from './helpers';

/**
 * specs/008: a running timer is filled in while it runs, its start moves, and
 * a forgotten start is made up for — in the browser, the way it is used.
 */

const MIN = 60_000;
const pad = (n: number) => String(n).padStart(2, '0');

/** No timer left from an earlier test; its booking is removed again. */
async function clearTimer(request: APIRequestContext) {
	const timer = (await api(request, 'timer.get')).data?.timer;
	if (!timer) return;
	const stopped = await api(request, 'timer.stop', { version: timer.version });
	if (stopped.data?.entry) {
		await api(request, 'entries.delete', { id: stopped.data.entry.id });
	}
}

async function timerState(request: APIRequestContext) {
	return (await api(request, 'timer.get')).data.timer;
}

test.describe('Running timer (specs/008)', () => {
	test.beforeEach(async ({ page }) => {
		await login(page, SEED.member);
		await clearTimer(page.request);
		await page.reload();
		await settled(page);
	});

	test.afterEach(async ({ page }) => {
		await clearTimer(page.request);
	});

	test('starts a forgotten timer 15 minutes in the past from the top bar', async ({ page }) => {
		await page.locator('.sw__meta').click();
		await page.getByTestId('project-option').first().click();

		await page.getByTestId('stopwatch-time').click();
		const dialog = page.locator('.app-dialog');
		await expect(dialog.getByText('Timer starten', { exact: true })).toBeVisible();
		await dialog.getByTestId('timer-start-15').click();
		await expect(dialog.getByTestId('timer-preview')).toContainText('00:15:');
		await dialog.getByTestId('timer-dialog-submit').click();
		await expect(dialog).toHaveCount(0);

		await expect(page.locator('.sw')).toHaveClass(/running/);
		await expect(page.locator('.sw__time')).toHaveText(/^00:1[56]:\d\d$/);
		const timer = await timerState(page.request);
		expect(Math.abs(Date.now() - timer.startedAt - 15 * MIN)).toBeLessThan(30_000);
	});

	test('fills in description, activity and an earlier start while it runs', async ({ page }) => {
		const started = await api(page.request, 'timer.start', { projectId: 'p-7211' });
		expect(started.status).toBe(200);
		await page.reload();
		await settled(page);

		// Typed in the dashboard while the clock runs, saved on Enter.
		const note = `Notiz im Lauf ${Date.now()}`;
		const field = page.getByTestId('timer-hero-description');
		await field.fill(note);
		await field.press('Enter');
		await expect.poll(async () => (await timerState(page.request)).description).toBe(note);

		// The dialog: activity and a start 30 minutes earlier, without stopping.
		await page.getByTestId('timer-hero-edit').click();
		const dialog = page.locator('.app-dialog');
		await expect(dialog.getByText('Laufende Zeit bearbeiten')).toBeVisible();
		await expect(dialog.locator('#timer-description')).toHaveValue(note);
		await dialog.getByRole('button', { name: 'Entwicklung' }).click();
		await dialog.getByTestId('timer-start-30').click();
		await dialog.getByTestId('timer-dialog-submit').click();
		await expect(dialog).toHaveCount(0);
		await expect(page.getByText('Timer aktualisiert')).toBeVisible();

		const timer = await timerState(page.request);
		expect(timer.state).toBe('running');
		expect(timer.activityId).toBe('act-dev');
		expect(Math.abs(Date.now() - timer.startedAt - 30 * MIN)).toBeLessThan(30_000);
		await expect(page.locator('.timerHero__time')).toContainText(/^00:(29|30|31):/);

		// Stopping books all of it; the booked entry opens for a last look.
		await page.locator('.sw__btn.danger').click();
		const booked = page.locator('.app-dialog');
		await expect(booked.getByText('Gestoppte Zeit gebucht')).toBeVisible();
		await expect(booked.locator('#modal-description')).toHaveValue(note);
		const start = new Date(timer.startedAt);
		await expect(booked.locator('#modal-start')).toHaveValue(
			`${pad(start.getHours())}:${pad(start.getMinutes())}`
		);
		await booked.getByRole('button', { name: 'Abbrechen' }).click();
		const entries = (
			await api(page.request, 'entries.list', {
				from: timer.startedAt - MIN,
				to: Date.now() + MIN
			})
		).data.entries as { id: string; description: string }[];
		const entry = entries.find((e) => e.description === note);
		expect(entry).toBeTruthy();
		await api(page.request, 'entries.delete', { id: entry!.id });
	});

	test('a new entry "still running" starts the timer at its start', async ({ page }) => {
		const startAt = new Date(Date.now() - 10 * MIN);
		await openNewEntryDialog(page);
		const dialog = page.locator('.app-dialog');
		await page.locator('#modal-project').click();
		await page.getByTestId('project-option').first().click();
		await dialog
			.locator('#modal-date')
			.fill(`${startAt.getFullYear()}-${pad(startAt.getMonth() + 1)}-${pad(startAt.getDate())}`);
		await dialog
			.locator('#modal-start')
			.fill(`${pad(startAt.getHours())}:${pad(startAt.getMinutes())}`);
		await dialog.locator('#modal-description').fill('Läuft seit eben');
		await dialog.getByTestId('entry-mode-running').click();
		await expect(dialog.getByTestId('entry-running-hint')).toBeVisible();
		await dialog.getByRole('button', { name: 'Timer starten' }).click();
		await expect(dialog).toHaveCount(0);

		await expect(page.locator('.sw')).toHaveClass(/running/);
		const timer = await timerState(page.request);
		startAt.setSeconds(0, 0);
		expect(timer.startedAt).toBe(startAt.getTime());
		expect(timer.description).toBe('Läuft seit eben');
	});

	test('refuses a start in the future in the dialog', async ({ page }) => {
		await api(page.request, 'timer.start', { projectId: 'p-7211' });
		await page.reload();
		await settled(page);
		await page.getByTestId('stopwatch-edit').click();
		const dialog = page.locator('.app-dialog');
		const later = new Date(Date.now() + 2 * 60 * MIN);
		await dialog
			.locator('#timer-start-date')
			.fill(`${later.getFullYear()}-${pad(later.getMonth() + 1)}-${pad(later.getDate())}`);
		await dialog
			.locator('#timer-start-time')
			.fill(`${pad(later.getHours())}:${pad(later.getMinutes())}`);
		await expect(dialog.getByTestId('timer-preview')).toContainText('in der Zukunft');
		await expect(dialog.getByTestId('timer-dialog-submit')).toBeDisabled();
	});
});
