import { test, expect } from '@playwright/test';
import { SEED, login } from './helpers';

test.describe('Authentication', () => {
	test('redirects signed-out users to /login', async ({ page }) => {
		await page.goto('/');
		await expect(page).toHaveURL(/\/login/);
		await expect(page.getByRole('heading', { name: 'Anmelden', exact: true })).toBeVisible();
	});

	test('wrong password shows an error, no redirect', async ({ page }) => {
		await page.goto('/login');
		await page.fill('input[name="email"]', SEED.orgadmin.email);
		await page.fill('input[name="password"]', 'falsch');
		await page.click('button[type="submit"]');

		await expect(page.getByText('Ungültige Anmeldedaten.')).toBeVisible();
		await expect(page).toHaveURL(/\/login/);
	});

	test('registration creates an account and leads to onboarding', async ({ page }) => {
		await page.goto('/register');
		await page.getByRole('button', { name: 'Nur für mich' }).click();
		await page.fill('input[name="firstName"]', 'Erika');
		await page.fill('input[name="lastName"]', 'Muster');
		await page.fill('input[name="email"]', `erika-${Date.now()}@example.com`);
		await page.fill('input[name="password"]', 'geheim-12345');
		await page.click('button[type="submit"]');

		await expect(page).toHaveURL(/\/onboarding/);
		await expect(page.getByText('Registrierung fehlgeschlagen')).toHaveCount(0);
	});

	test('correct seed credentials lead to the dashboard', async ({ page }) => {
		await login(page);
		await expect(page).not.toHaveURL(/\/login/);
		// The dashboard shows today's entries.
		await expect(page.getByText('Heutige Buchungen')).toBeVisible();
	});
});
