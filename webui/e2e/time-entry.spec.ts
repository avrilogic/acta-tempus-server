import { test, expect } from '@playwright/test';
import { api, login, openNewEntryDialog, settled } from './helpers';

test.describe('Time-entry dialog', () => {
	test.beforeEach(async ({ page }) => {
		await login(page);
	});

	test('has no task fields any more (refactoring regression)', async ({ page }) => {
		await openNewEntryDialog(page);
		const dialog = page.locator('.app-dialog');

		// The expected fields are there …
		await expect(dialog.getByText('Projekt', { exact: true })).toBeVisible();
		await expect(dialog.getByText('Tätigkeit', { exact: true })).toBeVisible();
		await expect(dialog.getByText('Beschreibung', { exact: true })).toBeVisible();

		// … the removed task/BLI UI is not.
		await expect(dialog.getByText('Aufgabe', { exact: false })).toHaveCount(0);
		await expect(dialog.getByText('BLI', { exact: false })).toHaveCount(0);
	});

	test('body does not scroll when the viewport has enough room (scrollbar fix)', async ({
		page
	}) => {
		await page.setViewportSize({ width: 1400, height: 1000 });
		await openNewEntryDialog(page);

		const body = page.locator('.app-dialog__body');
		await expect(body).toBeVisible();

		// No vertical overflow → no scrollbar (1px tolerance for subpixels).
		const overflow = await body.evaluate((el) => el.scrollHeight - el.clientHeight);
		expect(overflow).toBeLessThanOrEqual(1);
	});

	test('creates an entry that then appears in the day list', async ({ page }) => {
		const description = `E2E Buchung ${Date.now()}`;
		await openNewEntryDialog(page);

		// Pick a project in the combobox.
		await page.locator('#modal-project').click();
		await page.getByTestId('project-option').first().click();

		// Activity + duration + description.
		await page.getByRole('button', { name: 'Entwicklung' }).click();
		await page.locator('#modal-dur-h').fill('1');
		await page.locator('#modal-description').fill(description);

		await page.getByRole('button', { name: 'Speichern' }).click();

		// The dialog closes, the entry shows up in today's list.
		await expect(page.locator('.app-dialog')).toHaveCount(0);
		await expect(page.getByText(description)).toBeVisible();
	});

	test('deletes an entry from the edit dialog', async ({ page }) => {
		const description = `E2E Löschen ${Date.now()}`;
		const created = await api(page.request, 'entries.create', {
			projectId: 'p-7211',
			durationSec: 1800,
			description
		});
		expect(created.status).toBe(200);
		await page.reload();
		await settled(page);

		const row = page
			.locator('.entry, .entryRow, [class*="entry"]')
			.filter({ hasText: description });
		await row.first().hover();
		await row.first().getByTitle('Bearbeiten').click();
		await expect(page.locator('.app-dialog')).toBeVisible();

		// The shadcn alert dialog asks first; cancelling keeps the entry.
		const deleteButton = page.locator('.app-dialog').getByRole('button', { name: 'Löschen' });
		await deleteButton.click();
		const confirm = page.getByRole('alertdialog');
		await expect(confirm).toContainText('Eintrag löschen?');
		await confirm.getByRole('button', { name: 'Abbrechen' }).click();
		await expect(confirm).toHaveCount(0);
		await expect(page.locator('.app-dialog')).toBeVisible();

		await deleteButton.click();
		await page.getByRole('alertdialog').getByRole('button', { name: 'Löschen' }).click();
		await expect(page.locator('.app-dialog')).toHaveCount(0);
		await expect(page.getByText(description)).toHaveCount(0);
	});

	test('the week grid opens a cell in a card and its columns stay aligned (Meldung #2)', async ({
		page
	}) => {
		// A long description used to widen one row's column and cut off the rest.
		const description = `E2E Woche ${Date.now()} ${'Feldkatalog_alignment_'.repeat(8)}`;
		const created = await api(page.request, 'entries.create', {
			projectId: 'p-7211',
			durationSec: 2700,
			description
		});
		expect(created.status).toBe(200);
		await page.setViewportSize({ width: 1145, height: 919 });
		await page.goto('/time');
		await settled(page);

		const day = new Date(new Date().setHours(0, 0, 0, 0)).toISOString().slice(0, 10);
		const cell = page.locator(`[data-testid="week-cell"][data-key="p-7211:${day}"]`);
		const row = page.locator('.week__row').filter({ has: cell });
		const columns = async () => {
			const head = await page
				.locator('.week__hd > div')
				.evaluateAll((els) => els.map((el) => Math.round(el.getBoundingClientRect().left)));
			const body = await row
				.locator(':scope > div')
				.evaluateAll((els) => els.map((el) => Math.round(el.getBoundingClientRect().left)));
			return { head, body };
		};

		await expect(async () => {
			await cell.click();
			await expect(page.getByTestId('week-cell-card')).toBeVisible({ timeout: 1000 });
		}).toPass({ timeout: 10_000 });
		const card = page.getByTestId('week-cell-card');
		await expect(card.getByTestId('week-entry').filter({ hasText: description })).toBeVisible();

		// The grid does not move: every column of the row starts where its header starts.
		const { head, body } = await columns();
		expect(body).toHaveLength(9);
		for (let i = 0; i < head.length; i++)
			expect(Math.abs(head[i] - body[i])).toBeLessThanOrEqual(1);

		// The card stays inside the window.
		const box = (await card.boundingBox())!;
		expect(box.x).toBeGreaterThanOrEqual(0);
		expect(box.x + box.width).toBeLessThanOrEqual(1145);

		// Editing closes the card and opens the dialog.
		await card
			.getByTestId('week-entry')
			.filter({ hasText: description })
			.getByTitle('Bearbeiten')
			.click();
		await expect(page.locator('.app-dialog')).toBeVisible();
		await expect(page.getByTestId('week-cell-card')).toHaveCount(0);
		await page.keyboard.press('Escape');

		const id = (created.data as { id: string }).id;
		await api(page.request, 'entries.delete', { id });
	});
});
