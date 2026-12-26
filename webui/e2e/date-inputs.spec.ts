import { test, expect, type Locator, type Page } from '@playwright/test';
import { SEED, login, openNewEntryDialog, settled } from './helpers';

/**
 * specs/011: the app's own date and time fields in the browser — typing, the
 * calendar with the WAI-ARIA keys, the time choice, a period with half days,
 * the sheet on a phone and the password-manager attributes. The grammar
 * itself is tested without a browser in `tests/rules/date-input.test.ts`.
 */

const pad = (n: number) => String(n).padStart(2, '0');
const shown = (d: Date) => `${pad(d.getDate())}.${pad(d.getMonth() + 1)}.${d.getFullYear()}`;
const key = (d: Date) => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;

/** The picker button inside the field box of an input. */
function pickerButton(input: Locator) {
	return input.locator('xpath=ancestor::div[contains(@class,"dt-field__box")]').locator('button');
}

async function openDevPage(page: Page) {
	// Exists for the dev server and for a browser under test (routes/dev/inputs/+page.ts).
	await page.goto('/dev/inputs');
	await settled(page);
}

async function devValues(page: Page) {
	return JSON.parse((await page.getByTestId('dev-values').textContent()) ?? '{}');
}

test.describe('Date and time fields (specs/011)', () => {
	test.beforeEach(async ({ page }) => {
		await login(page, SEED.member);
	});

	test('a date is typed: short forms, words, ISO, arrows and errors', async ({ page }) => {
		await openNewEntryDialog(page);
		const dialog = page.locator('.app-dialog');
		const date = dialog.locator('#modal-date');
		const year = new Date().getFullYear();

		await date.fill('19.11');
		await expect(dialog.locator('#modal-date-echo')).toContainText(`19.11.${year}`);
		await date.press('Tab');
		await expect(date).toHaveValue(`19.11.${year}`);

		const yesterday = new Date();
		yesterday.setDate(yesterday.getDate() - 1);
		await date.fill('gestern');
		await date.press('Tab');
		await expect(date).toHaveValue(shown(yesterday));

		// The ISO form is taken while typing; the arrows step from it.
		await date.fill('2026-11-19');
		await date.press('ArrowUp');
		await expect(date).toHaveValue('20.11.2026');
		await date.press('PageDown');
		await expect(date).toHaveValue('20.10.2026');

		await date.fill('31.02.2026');
		await date.press('Tab');
		await expect(date).toHaveAttribute('aria-invalid', 'true');
		await expect(dialog.locator('#modal-date-error')).toContainText('Datum nicht erkannt');
		await expect(date).toHaveAttribute('aria-describedby', /modal-date-error/);
	});

	test('a time is typed and stepped', async ({ page }) => {
		await openNewEntryDialog(page);
		const dialog = page.locator('.app-dialog');
		const start = dialog.locator('#modal-start');

		await start.fill('830');
		await start.press('Tab');
		await expect(start).toHaveValue('08:30');
		await start.focus();
		await start.press('ArrowUp');
		await expect(start).toHaveValue('08:45');
		await start.press('Shift+ArrowUp');
		await expect(start).toHaveValue('08:46');
		await start.press('ArrowDown');
		await expect(start).toHaveValue('08:45');

		await start.fill('8:5');
		await start.press('Tab');
		await expect(start).toHaveValue('08:05');

		await start.fill('25:00');
		await start.press('Tab');
		await expect(dialog.locator('#modal-start-error')).toContainText('Uhrzeit nicht erkannt');
	});

	test('the calendar follows the WAI-ARIA keys and gives the focus back', async ({ page }) => {
		await openNewEntryDialog(page);
		const dialog = page.locator('.app-dialog');
		const date = dialog.locator('#modal-date');
		await date.fill('19.11.2026');
		await date.press('Tab');
		const button = pickerButton(date);
		await expect(button).toHaveAccessibleName(
			'Kalender öffnen, gewählt: Donnerstag, 19. November 2026'
		);

		await button.click();
		const popover = page.getByTestId('date-picker-popover');
		await expect(popover).toBeVisible();
		await expect(popover.locator('thead th').first()).toHaveText('Mo');
		const focused = page.locator(':focus');
		await expect(focused).toHaveAttribute('data-value', '2026-11-19');

		await page.keyboard.press('PageDown');
		await expect(focused).toHaveAttribute('data-value', '2026-12-19');
		await page.keyboard.press('Home');
		await expect(focused).toHaveAttribute('data-value', '2026-12-14');
		await page.keyboard.press('End');
		await expect(focused).toHaveAttribute('data-value', '2026-12-20');
		await page.keyboard.press('Shift+PageUp');
		await expect(focused).toHaveAttribute('data-value', '2025-12-20');
		await page.keyboard.press('ArrowRight');
		await expect(focused).toHaveAttribute('data-value', '2025-12-21');

		// Escape: closed, unchanged, focus back on the button.
		await page.keyboard.press('Escape');
		await expect(popover).toHaveCount(0);
		await expect(button).toBeFocused();
		await expect(date).toHaveValue('19.11.2026');
		await expect(dialog).toBeVisible();

		// Enter chooses the focused day.
		await button.press('Enter');
		await expect(page.locator(':focus')).toHaveAttribute('data-value', '2026-11-19');
		await page.keyboard.press('ArrowLeft');
		await page.keyboard.press('Enter');
		await expect(page.getByTestId('date-picker-popover')).toHaveCount(0);
		await expect(date).toHaveValue('18.11.2026');
		await expect(button).toBeFocused();
	});

	test('the head of the calendar turns to a month and a year', async ({ page }) => {
		await openNewEntryDialog(page);
		const date = page.locator('.app-dialog #modal-date');
		await date.fill('19.11.2026');
		await pickerButton(date).click();
		const calendar = page.locator('.dt-calendar');

		await calendar.getByRole('combobox', { name: 'Monat' }).click();
		await page.getByRole('option', { name: 'März' }).click();
		await calendar.getByRole('combobox', { name: 'Jahr' }).click();
		await page.getByRole('option', { name: '2025' }).click();
		// The calendar is still open, and a day of the chosen month can be taken.
		await calendar.getByRole('button', { name: 'Mittwoch, 12. März 2025' }).click();
		await expect(date).toHaveValue('12.03.2025');
	});

	test('the time choice sets hour and minute in two clicks', async ({ page }) => {
		await openNewEntryDialog(page);
		const start = page.locator('.app-dialog #modal-start');
		await pickerButton(start).click();
		const choice = page.getByTestId('time-picker');
		await expect(choice).toBeVisible();
		await choice.getByTestId('time-hour-9').click();
		await choice.getByTestId('time-minute-45').click();
		await expect(choice).toHaveCount(0);
		await expect(start).toHaveValue('09:45');

		await pickerButton(start).click();
		await page.getByTestId('time-picker').getByRole('button', { name: 'Jetzt' }).click();
		await expect(start).toHaveValue(/^\d\d:\d\d$/);
	});

	test('password managers stay out of the date and time fields', async ({ page }) => {
		await openNewEntryDialog(page);
		for (const id of ['#modal-date', '#modal-start']) {
			const field = page.locator(`.app-dialog ${id}`);
			await expect(field).toHaveAttribute('autocomplete', 'off');
			await expect(field).toHaveAttribute('data-1p-ignore', '');
			await expect(field).toHaveAttribute('data-lpignore', 'true');
			await expect(field).toHaveAttribute('data-bwignore', '');
			await expect(field).toHaveAttribute('data-form-type', 'other');
		}
	});

	test('min, max and disabled', async ({ page }) => {
		await openDevPage(page);
		const bounded = page.locator('#dev-bounded');
		await bounded.fill('24.12.2025');
		await bounded.press('Tab');
		await expect(page.locator('#dev-bounded-error')).toHaveText('Frühestens 10.11.2026');

		await bounded.fill('15.11.2026');
		await bounded.press('Tab');
		await expect(page.locator('#dev-bounded-error')).toHaveCount(0);
		// Arrow keys stop at the latest day.
		await bounded.press('PageUp');
		await expect(bounded).toHaveValue('20.11.2026');

		await pickerButton(bounded).click();
		const popover = page.getByTestId('date-picker-popover');
		await expect(popover.locator('[data-bits-day][data-value="2026-11-21"]')).toHaveAttribute(
			'data-disabled',
			''
		);
		await expect(popover.locator('[data-bits-day][data-value="2026-11-09"]')).toHaveAttribute(
			'data-disabled',
			''
		);
		// A click into another field closes the calendar and leaves the focus there.
		await page.locator('#dev-date').click();
		await expect(popover).toHaveCount(0);
		await expect(page.locator('#dev-date')).toBeFocused();

		await expect(page.locator('#dev-disabled')).toBeDisabled();
		await expect(pickerButton(page.locator('#dev-disabled'))).toBeDisabled();
	});
});

test.describe('Periods (specs/011)', () => {
	test('two clicks choose a period; a typed start moves the end', async ({ page }) => {
		await login(page, SEED.orgadmin);
		await page.goto('/reports');
		await settled(page);
		await page.getByRole('button', { name: 'Export' }).first().click();
		const dialog = page.locator('.app-dialog');
		const from = dialog.locator('#export-from');
		const to = dialog.locator('#export-to');

		await from.fill('03.11.2026');
		await from.press('Tab');
		await to.fill('07.11.2026');
		await to.press('Tab');
		await expect(dialog.getByTestId('range-days')).toHaveText('5 Tage');

		await from.fill('10.11.2026');
		await from.press('Tab');
		await expect(to).toHaveValue('10.11.2026');
		await expect(dialog.getByTestId('range-days')).toHaveText('1 Tag');

		await to.fill('01.11.2026');
		await to.press('Tab');
		await expect(dialog.locator('#export-to-error')).toHaveText('Das Ende liegt vor dem Beginn');

		// From "Von": the first click is the start, the second the end.
		await dialog.getByTestId('range-picker-from').click();
		const popover = page.getByTestId('date-picker-popover');
		const day = (k: string) =>
			popover.locator(`[data-bits-day][data-value="${k}"]:not([data-outside-month])`);
		await day('2026-11-16').click();
		await expect(popover).toContainText('Letzten Tag wählen');
		await day('2026-11-20').click();
		await expect(popover).toHaveCount(0);
		await expect(from).toHaveValue('16.11.2026');
		await expect(to).toHaveValue('20.11.2026');
		await expect(dialog.getByTestId('range-days')).toHaveText('5 Tage');

		// From "Bis": one click sets the end.
		await dialog.getByTestId('range-picker-to').click();
		await day('2026-11-25').click();
		await expect(page.getByTestId('date-picker-popover')).toHaveCount(0);
		await expect(from).toHaveValue('16.11.2026');
		await expect(to).toHaveValue('25.11.2026');
	});

	test('half days at the start and the end, one for a single day', async ({ page }) => {
		await login(page, SEED.member);
		await openDevPage(page);
		await page.locator('#dev-from').fill('2026-12-21');
		await page.locator('#dev-to').fill('2026-12-23');
		await page.locator('#dev-to').press('Tab');
		await page.getByTestId('range-half-start').click();
		await page.getByTestId('range-half-end').click();
		expect(await devValues(page)).toMatchObject({
			from: '2026-12-21',
			to: '2026-12-23',
			halfStart: true,
			halfEnd: true
		});

		await page.locator('#dev-to').fill('21.12.2026');
		await page.locator('#dev-to').press('Tab');
		await expect(page.getByTestId('range-half-day')).toBeVisible();
		await expect(page.getByTestId('range-half-end')).toHaveCount(0);
		expect(await devValues(page)).toMatchObject({
			to: '2026-12-21',
			halfStart: true,
			halfEnd: false
		});
	});
});

test.describe('Phone (specs/011)', () => {
	test.use({ viewport: { width: 390, height: 844 } });

	test('date and time open as a sheet with large targets', async ({ page }) => {
		await login(page, SEED.member);
		await openNewEntryDialog(page);
		const dialog = page.locator('.app-dialog');
		const date = dialog.locator('#modal-date');
		await expect(date).toHaveAttribute('inputmode', 'decimal');
		await expect(dialog.locator('#modal-start')).toHaveAttribute('inputmode', 'numeric');

		await pickerButton(date).click();
		const sheet = page.getByTestId('date-picker-sheet');
		await expect(sheet).toBeVisible();
		await expect(sheet.getByRole('button', { name: 'Schließen' })).toBeVisible();
		const first = new Date();
		first.setDate(1);
		const day = sheet.locator(`[data-bits-day][data-value="${key(first)}"]`);
		const box = (await day.boundingBox())!;
		expect(box.height).toBeGreaterThanOrEqual(44);
		expect(box.width).toBeGreaterThanOrEqual(44);
		await day.click();
		await expect(sheet).toBeHidden();
		await expect(date).toHaveValue(shown(first));

		const start = dialog.locator('#modal-start');
		await pickerButton(start).click();
		const choice = page.getByTestId('time-picker');
		await expect(page.getByTestId('date-picker-sheet')).toBeVisible();
		const hour = choice.getByTestId('time-hour-7');
		expect((await hour.boundingBox())!.height).toBeGreaterThanOrEqual(44);
		await hour.click();
		await choice.getByTestId('time-minute-30').click();
		await expect(page.getByTestId('date-picker-sheet')).toBeHidden();
		await expect(start).toHaveValue('07:30');
	});
});
