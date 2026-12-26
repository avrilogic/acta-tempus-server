import { test, expect, type APIRequestContext, type Page } from '@playwright/test';
import { SEED, api, login, settled } from './helpers';

/**
 * specs/009: the week calendar with entries, the entry menu (right-click and
 * "…"), drag to move with undo, the menu on free time, and the day field of
 * the edit dialog that used to keep the entry on its old day.
 */

const HOUR_PX = 44;
const pad = (n: number) => String(n).padStart(2, '0');
/** A fixed past week, so the tests do not depend on today (Mon 16 – Sun 22 Nov 2026). */
const MONDAY = { y: 2026, m: 10, d: 16 };
const at = (dayOffset: number, h: number, min = 0) =>
	new Date(MONDAY.y, MONDAY.m, MONDAY.d + dayOffset, h, min).getTime();

async function createEntry(
	request: APIRequestContext,
	startedAt: number,
	durationSec: number,
	description: string
) {
	const r = await api(request, 'entries.create', {
		projectId: 'p-7211',
		activityId: 'act-dev',
		startedAt,
		durationSec,
		description
	});
	expect(r.status).toBe(200);
	return r.data.id as string;
}

async function entryStart(request: APIRequestContext, id: string) {
	const r = await api(request, 'entries.list', { from: at(-7, 0), to: at(14, 0) });
	return (r.data.entries as { id: string; startedAt: number }[]).find((e) => e.id === id)
		?.startedAt;
}

async function openWeek(page: Page) {
	await page.goto('/calendar?view=week&date=2026-11-16');
	await expect(page.getByTestId('calendar-label')).toContainText('KW 47');
	await settled(page);
}

/** Scrolls the week so that `hour` is near the top of the visible area. */
async function scrollTo(page: Page, hour: number) {
	await page
		.locator('.cw__scroll')
		.evaluate((el, top) => (el.scrollTop = top), Math.max(0, hour - 1) * HOUR_PX);
}

test.describe('Calendar with entries (specs/009)', () => {
	test.beforeEach(async ({ page }) => {
		await login(page, SEED.member);
	});

	test('the edit dialog moves an entry to another day (bug fix)', async ({ page }) => {
		const today = new Date();
		const description = `Falscher Tag ${Date.now()}`;
		const id = await createEntry(
			page.request,
			new Date(today.getFullYear(), today.getMonth(), today.getDate(), 6, 0).getTime(),
			1800,
			description
		);
		await page.reload();
		await settled(page);

		const row = page.getByTestId('dashboard-entry').filter({ hasText: description });
		await row.getByTitle('Bearbeiten').click();
		const dialog = page.locator('.app-dialog');
		const yesterday = new Date(today.getFullYear(), today.getMonth(), today.getDate() - 1);
		await dialog
			.locator('#modal-date')
			.fill(
				`${yesterday.getFullYear()}-${pad(yesterday.getMonth() + 1)}-${pad(yesterday.getDate())}`
			);
		await dialog.getByRole('button', { name: 'Speichern' }).click();
		await expect(dialog).toHaveCount(0);

		// Gone from today's list, booked on yesterday at the same time.
		await expect(page.getByText(description)).toHaveCount(0);
		const list = await api(page.request, 'entries.list', {
			from: yesterday.getTime(),
			to: yesterday.getTime() + 24 * 3600 * 1000
		});
		const moved = (list.data.entries as { id: string; startedAt: number }[]).find(
			(e) => e.id === id
		);
		expect(moved?.startedAt).toBe(
			new Date(yesterday.getFullYear(), yesterday.getMonth(), yesterday.getDate(), 6, 0).getTime()
		);
		await api(page.request, 'entries.delete', { id });
	});

	test('shows the week and moves an entry to the next day from the context menu, with undo', async ({
		page
	}) => {
		const id = await createEntry(page.request, at(0, 10), 3600, `Menü ${Date.now()}`);
		await openWeek(page);
		const block = page.locator(`[data-entry-id="${id}"]`);
		await expect(
			page.getByTestId('calendar-day-0').locator(`[data-entry-id="${id}"]`)
		).toBeVisible();

		await block.click({ button: 'right' });
		const menu = page.getByTestId('entry-context-menu');
		await expect(menu).toBeVisible();
		await menu.getByTestId('entry-menu-move').hover();
		await page.getByTestId('entry-menu-next-day').click();

		await expect(page.getByText('Eintrag verschoben auf 17.11.2026')).toBeVisible();
		await expect(
			page.getByTestId('calendar-day-1').locator(`[data-entry-id="${id}"]`)
		).toBeVisible();
		expect(await entryStart(page.request, id)).toBe(at(1, 10));

		await page.getByRole('button', { name: 'Rückgängig' }).click();
		await expect(
			page.getByTestId('calendar-day-0').locator(`[data-entry-id="${id}"]`)
		).toBeVisible();
		expect(await entryStart(page.request, id)).toBe(at(0, 10));
		await api(page.request, 'entries.delete', { id });
	});

	test('drags an entry to another day and time', async ({ page }) => {
		const id = await createEntry(page.request, at(0, 9), 3600, `Ziehen ${Date.now()}`);
		await openWeek(page);
		await scrollTo(page, 9);

		const block = page.locator(`[data-entry-id="${id}"]`);
		const from = (await block.boundingBox())!;
		const target = (await page.getByTestId('calendar-day-2').boundingBox())!;
		const x0 = from.x + from.width / 2;
		const y0 = from.y + 6;
		await page.mouse.move(x0, y0);
		await page.mouse.down();
		// Wednesday, five hours later: 14:00.
		await page.mouse.move(target.x + target.width / 2, y0 + 5 * HOUR_PX, { steps: 12 });
		await expect(page.getByTestId('calendar-drag-ghost')).toContainText('14:00');
		await page.mouse.up();

		await expect(page.getByText('Eintrag verschoben auf 18.11.2026')).toBeVisible();
		await expect(
			page.getByTestId('calendar-day-2').locator(`[data-entry-id="${id}"]`)
		).toBeVisible();
		expect(await entryStart(page.request, id)).toBe(at(2, 14));
		await api(page.request, 'entries.delete', { id });
	});

	test('Escape cancels a drag', async ({ page }) => {
		const id = await createEntry(page.request, at(3, 9), 1800, `Abbruch ${Date.now()}`);
		await openWeek(page);
		await scrollTo(page, 9);
		const block = page.locator(`[data-entry-id="${id}"]`);
		const from = (await block.boundingBox())!;
		await page.mouse.move(from.x + from.width / 2, from.y + 4);
		await page.mouse.down();
		await page.mouse.move(from.x + from.width / 2, from.y + 4 + 2 * HOUR_PX, { steps: 6 });
		await expect(page.getByTestId('calendar-drag-ghost')).toBeVisible();
		await page.keyboard.press('Escape');
		await page.mouse.up();
		await expect(page.getByTestId('calendar-drag-ghost')).toHaveCount(0);
		expect(await entryStart(page.request, id)).toBe(at(3, 9));
		await api(page.request, 'entries.delete', { id });
	});

	test('the hour column zooms like a chart axis; free time and the middle button pan', async ({
		page
	}) => {
		const id = await createEntry(page.request, at(2, 10), 3600, `Schwenken ${Date.now()}`);
		await openWeek(page);
		await scrollTo(page, 9);
		const scroll = page.locator('.cw__scroll');
		const scrollTop = () => scroll.evaluate((el) => el.scrollTop);
		const view = (await scroll.boundingBox())!;

		// Dragging the hour column down stretches the axis; a double click resets it.
		const axis = (await page.getByTestId('calendar-axis').boundingBox())!;
		const ax = axis.x + axis.width / 2;
		const ay = view.y + 200;
		await page.mouse.move(ax, ay);
		await page.mouse.down();
		await page.mouse.move(ax, ay + 80, { steps: 8 });
		await page.mouse.up();
		const percent = await page.getByTestId('calendar-zoom-reset').textContent();
		expect(Number(percent!.replace(/\D/g, ''))).toBeGreaterThan(150);
		await page.mouse.dblclick(ax, ay);
		await expect(page.getByTestId('calendar-zoom-reset')).toHaveText('100 %');

		// Dragging free time pans the week.
		const sunday = (await page.getByTestId('calendar-day-6').boundingBox())!;
		const px = sunday.x + sunday.width / 2;
		const py = view.y + 300;
		const before = await scrollTop();
		await page.mouse.move(px, py);
		await page.mouse.down();
		await page.mouse.move(px, py - 120, { steps: 8 });
		await page.mouse.up();
		expect(Math.abs((await scrollTop()) - (before + 120))).toBeLessThan(3);

		// The middle button pans on an entry too, and leaves the entry where it is.
		const block = (await page.locator(`[data-entry-id="${id}"]`).boundingBox())!;
		const bx = block.x + block.width / 2;
		const by = block.y + 10;
		const beforeMiddle = await scrollTop();
		await page.mouse.move(bx, by);
		await page.mouse.down({ button: 'middle' });
		await page.mouse.move(bx, by + 60, { steps: 6 });
		await expect(page.getByTestId('calendar-drag-ghost')).toHaveCount(0);
		await page.mouse.up({ button: 'middle' });
		expect(Math.abs((await scrollTop()) - (beforeMiddle - 60))).toBeLessThan(3);
		expect(await entryStart(page.request, id)).toBe(at(2, 10));
		await api(page.request, 'entries.delete', { id });
	});

	test('right-click on free time offers a new entry at that time', async ({ page }) => {
		await openWeek(page);
		await scrollTo(page, 14);
		const col = (await page.getByTestId('calendar-day-3').boundingBox())!;
		// 15:00 on Thursday; the box already includes the scroll offset.
		await page.mouse.click(col.x + col.width / 2, col.y + 15 * HOUR_PX + 6, { button: 'right' });
		const item = page.getByTestId('slot-new-entry');
		await expect(item).toHaveText('Neuer Eintrag um 15:00');
		await item.click();
		const dialog = page.locator('.app-dialog');
		await expect(dialog.locator('#modal-date')).toHaveValue('19.11.2026');
		await expect(dialog.locator('#modal-start')).toHaveValue('15:00');
	});

	test('duplicates and moves entries from the "…" menu of the dashboard', async ({ page }) => {
		const today = new Date();
		const description = `Duplikat ${Date.now()}`;
		const id = await createEntry(
			page.request,
			new Date(today.getFullYear(), today.getMonth(), today.getDate(), 5, 0).getTime(),
			900,
			description
		);
		await page.reload();
		await settled(page);

		const rows = page.getByTestId('dashboard-entry').filter({ hasText: description });
		await rows.first().getByTestId('entry-menu-button').click();
		await page.getByTestId('entry-menu-duplicate').click();
		await expect(page.getByText('Eintrag dupliziert')).toBeVisible();
		await expect(rows).toHaveCount(2);

		// Right-click on the copy: billable → internal.
		await rows.first().click({ button: 'right' });
		await page.getByTestId('entry-menu-billable').click();
		await expect(rows.filter({ hasText: 'intern' })).toHaveCount(1);

		const list = await api(page.request, 'entries.list', {
			from: new Date(today.getFullYear(), today.getMonth(), today.getDate()).getTime(),
			to: Date.now() + 24 * 3600 * 1000
		});
		for (const e of (list.data.entries as { id: string; description: string }[]).filter(
			(e) => e.description === description
		)) {
			await api(page.request, 'entries.delete', { id: e.id });
		}
		expect(id).toBeTruthy();
	});

	test('month view shows booked hours and opens the week of a day', async ({ page }) => {
		const id = await createEntry(
			page.request,
			at(-6, 9),
			2 * 3600 + 30 * 60,
			`Monat ${Date.now()}`
		);
		await page.goto('/calendar?view=month&date=2026-11-01');
		const day = page.locator('[data-testid="calendar-month-day"][data-date="2026-11-10"]');
		await expect(day).toContainText('02:30 h');

		await day.click({ button: 'right' });
		await expect(page.getByTestId('calendar-day-menu')).toBeVisible();
		await page.getByTestId('day-show-week').click();
		await expect(page.getByTestId('calendar-label')).toContainText('KW 46');
		await expect(page.locator(`[data-entry-id="${id}"]`)).toBeAttached();
		await api(page.request, 'entries.delete', { id });
	});
});
