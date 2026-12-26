import { test, expect, type Locator } from '@playwright/test';
import { login } from './helpers';

/**
 * Password managers stay out of every field except a login's (`$lib/no-fill.ts`):
 * a manager that fills a login into a settings form overwrites the settings when
 * they are saved.
 */

const ATTRIBUTES = [
	'autocomplete',
	'data-1p-ignore',
	'data-lpignore',
	'data-bwignore',
	'data-form-type'
] as const;

function fillAttributes(field: Locator) {
	return field.evaluate(
		(el, names) => Object.fromEntries(names.map((name) => [name, el.getAttribute(name)])),
		[...ATTRIBUTES]
	);
}

const blocked = (autocomplete: string) => ({
	autocomplete,
	'data-1p-ignore': '',
	'data-lpignore': 'true',
	'data-bwignore': '',
	'data-form-type': 'other'
});

const fillable = (autocomplete: string) => ({
	autocomplete,
	'data-1p-ignore': null,
	'data-lpignore': null,
	'data-bwignore': null,
	'data-form-type': null
});

test.describe('Password managers', () => {
	test('fill the login form', async ({ page }) => {
		await page.goto('/login');
		expect(await fillAttributes(page.locator('input[name="email"]'))).toEqual(fillable('username'));
		expect(await fillAttributes(page.locator('input[name="password"]'))).toEqual(
			fillable('current-password')
		);
	});

	test('stay out of the settings (Einstellungen → Arbeitszeit)', async ({ page }) => {
		await login(page);
		await page.goto('/settings/worktime');
		const weeklyHours = page.locator('input[name="weeklyHoursTarget"]');
		await expect(weeklyHours).toBeVisible();
		expect(await fillAttributes(weeklyHours)).toEqual(blocked('off'));
	});

	test('fill only the current password when changing it', async ({ page }) => {
		await login(page);
		await page.goto('/profile');
		expect(await fillAttributes(page.locator('#currentPassword'))).toEqual(
			fillable('current-password')
		);
		expect(await fillAttributes(page.locator('#newPassword'))).toEqual(blocked('new-password'));
		expect(await fillAttributes(page.locator('#confirmPassword'))).toEqual(blocked('new-password'));
	});
});
