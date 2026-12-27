import { test, expect, type Page } from '@playwright/test';
import { sql } from './db';
import { SEED, api, frameData, freshPage, login, settled } from './helpers';
import { startProvider } from './provider';

/**
 * Signing in with a provider (specs/020 US2, US3). The one of the installation
 * is `e2e/provider.ts`; that of an organisation must be on the internet, so its
 * trips are in backend/crates/accounts/tests/providers.rs and here is what its
 * settings do to the pages.
 */
test.skip(!!process.env.E2E_BASE_URL, 'needs the provider of playwright.config.ts');

let there: Awaited<ReturnType<typeof startProvider>>;
test.beforeAll(async () => (there = await startProvider()));
test.afterAll(() => there.stop());

const provider = (page: Page) => page.getByTestId('provider');
const signOut = (page: Page) => page.context().clearCookies();

async function nordlicht(settings: { enabled: boolean; required: boolean } | null) {
	const [{ id }] = await sql('select id from organizations where slug = $1', ['nordlicht']);
	await sql('delete from org_providers where org_id = $1', [id]);
	if (settings)
		await sql(
			`insert into org_providers (org_id, label, issuer, client_id, client_secret, tested_at, enabled, required, updated_at)
			 values ($1, 'Entra', 'https://login.nordlicht.example', 'acta', 'x', 1, $2, $3, 1)`,
			[id, settings.enabled, settings.required]
		);
	return id as string;
}

test.describe('The provider of the installation', () => {
	test('makes an account without a password and opens it', async ({ page }) => {
		const email = `ada-${Date.now()}@example.com`;
		await page.goto('/login?redirectTo=%2Fprofile');

		there.comes(null);
		await provider(page).click();
		await expect(page.getByTestId('provider-problem')).toHaveText(
			'Die Anmeldung wurde abgebrochen.'
		);

		there.comes({ sub: `s-${email}`, email, name: 'Ada Lovelace' });
		await page.goto('/login?redirectTo=%2Fprofile');
		await expect(provider(page)).toHaveText('Weiter mit Testdienst');
		await provider(page).click();
		await expect(page).toHaveURL('/connect');
		await page.getByRole('link', { name: 'Neues Konto anlegen' }).click();
		await expect(page.locator('input[name="firstName"]')).toHaveValue('Ada');
		await expect(page.locator('input[name="lastName"]')).toHaveValue('Lovelace');
		await expect(page.locator('input[name="email"]')).toHaveValue(email);
		await expect(page.locator('input[type="password"]')).toHaveCount(0);
		await page.getByRole('button', { name: 'Nur für mich' }).click();
		await page.locator('button[type="submit"]').click();
		await expect(page).not.toHaveURL(/register|connect/);
		await api(page.request, 'onboarding.skip');

		// The next time it leads straight in, to the page asked for.
		await signOut(page);
		await page.goto('/profile');
		await provider(page).click();
		await expect(page).toHaveURL('/profile');
		await expect(page.getByTestId('ways')).toContainText('Testdienst');

		// Without a password the only way in stays.
		await page.getByRole('button', { name: 'Trennen' }).click();
		await expect(page.getByTestId('ways').getByText('Testdienst')).toBeVisible();
		await expect(page.locator('input[name="currentPassword"]')).toHaveCount(0);
		await page.fill('input[name="newPassword"]', 'geheim-123');
		await page.fill('input[name="confirmPassword"]', 'geheim-123');
		await page.getByRole('button', { name: 'Passwort ändern' }).click();
		await expect(page.locator('input[name="currentPassword"]')).toBeVisible();
		await page.getByRole('button', { name: 'Trennen' }).click();
		const asked = page.locator('.app-dialog');
		await asked.locator('input[name="password"]').fill('falsch');
		await asked.getByRole('button', { name: 'Bestätigen' }).click();
		await expect(asked).toContainText('Das Passwort stimmt nicht');
		await asked.locator('input[name="password"]').fill('geheim-123');
		await asked.getByRole('button', { name: 'Bestätigen' }).click();
		await expect(asked).toBeHidden();
		await expect(page.getByRole('button', { name: 'Mit Testdienst verbinden' })).toBeVisible();
	});

	test('is connected with an account by its password, once', async ({ page }) => {
		there.comes({ sub: `kai-${Date.now()}`, email: SEED.member.email, name: 'Kai Anders' });
		await page.goto('/login?redirectTo=%2Fcalendar');
		await provider(page).click();
		await page.getByRole('button', { name: 'Ja, verbinden' }).click();
		await page.fill('input[name="email"]', SEED.member.email);
		await page.fill('input[name="password"]', SEED.member.password);
		await page.getByRole('button', { name: 'Verbinden' }).click();
		await expect(page).toHaveURL('/calendar');
		await signOut(page);
		await page.goto('/login');
		await provider(page).click();
		await expect(page).toHaveURL('/');
		expect((await frameData(page.request)).currentUser.email).toBe(SEED.member.email);
		await sql('delete from identities');
	});
});

test.describe('The provider of an organisation', () => {
	test.afterEach(async () => void (await nordlicht(null)));

	test('is set up by its admin, with their password', async ({ page }) => {
		await login(page);
		await page.goto('/settings');
		await page.getByTestId('tab-sign-in').click();
		await expect(page.getByTestId('provider-redirect')).toHaveText(
			/^http:\/\/localhost:4173\/api\/auth\/callback\/[\w-]+$/
		);
		await page.fill('input[name="label"]', 'Entra');
		await page.fill('input[name="issuer"]', 'http://login.nordlicht.example');
		await page.fill('input[name="clientId"]', 'acta');
		await page.fill('input[name="clientSecret"]', 'geheim');
		const save = page.getByTestId('org-provider').getByRole('button', { name: 'Speichern' });
		await save.click();
		await expect(page.getByText('Die Adresse beginnt mit https://')).toBeVisible();
		await page.fill('input[name="issuer"]', 'https://login.nordlicht.example');
		await save.click();
		const asked = page.locator('.app-dialog');
		await asked.locator('input[name="password"]').fill(SEED.orgadmin.password);
		await asked.getByRole('button', { name: 'Bestätigen' }).click();
		await expect(page.getByTestId('provider-state')).toHaveText('Noch nicht ausprobiert');
		await expect(page.locator('#provider-enabled')).toBeDisabled();
		// Nothing is there: said on this page, and nothing changes.
		await provider(page).click();
		await expect(page.locator('[data-sonner-toast][data-type="error"]')).toContainText(
			/Anmeldedienst/
		);
		const [row] = await sql('select client_secret, tested_at from org_providers');
		expect(row.client_secret).not.toContain('geheim');
		expect(row.tested_at).toBeNull();
	});

	test('stands at the door, beside the password or alone', async ({ page, browser }) => {
		await nordlicht({ enabled: true, required: false });
		await page.goto('/enter/nordlicht');
		await expect(provider(page)).toHaveText('Weiter mit Entra');
		await expect(page.locator('input[name="password"]')).toBeVisible();

		const id = await nordlicht({ enabled: true, required: true });
		await page.goto('/enter/nordlicht?to=%2Fprojects');
		await expect(provider(page)).toBeVisible();
		await expect(page.locator('input[name="password"]')).toHaveCount(0);

		// The password opens the account, not this organisation.
		await login(page, SEED.member);
		await expect(page).toHaveURL('/enter/nordlicht?to=%2F');
		await expect(page.getByTestId('door-refusal')).toContainText('nur über Entra');
		await page.goto('/projects');
		await expect(page).toHaveURL('/enter/nordlicht?to=%2Fprojects');
		await page.goto('/profile');
		await expect(page).toHaveURL('/profile');
		expect((await api(page.request, 'masterData.list')).data.projects).toEqual([]);

		// Somebody has to be able to help.
		const admin = await freshPage(browser);
		await login(admin, SEED.superadmin);
		await admin.goto(`/admin/organizations/${id}`);
		await admin.getByRole('button', { name: 'Pflicht aufheben' }).click();
		await expect(admin.getByTestId('org-provider-required')).toHaveCount(0);
		await page.goto('/projects');
		await expect(page).toHaveURL('/projects');
		await settled(page);
	});
});
