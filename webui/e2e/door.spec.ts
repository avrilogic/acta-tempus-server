import { test, expect, type Page } from '@playwright/test';
import { sql } from './db';
import { SEED, api, freshPage, frameData, login, register, settled } from './helpers';

/**
 * The address of an organisation (specs/020): `/enter/<slug>`, and in front of
 * a host of `SITE_HOSTS` `<slug>.<host>`. Here that host is `start.localhost`;
 * Chrome takes all names under localhost for this machine.
 */
const at = (host: string, path = '/') => {
	const base = new URL(test.info().project.use.baseURL!);
	return `http://${host}:${base.port}${path}`;
};

async function signIn(page: Page, user: { email: string; password: string }) {
	await page.fill('input[name="email"]', user.email);
	await page.fill('input[name="password"]', user.password);
	await page.click('button[type="submit"]');
}

test.describe('Door of an organisation', () => {
	test('its host leads through the sign-in to the page asked for', async ({ page }) => {
		test.skip(!!process.env.E2E_BASE_URL && !process.env.E2E_SITE, 'E2E_SITE=1 with SITE_HOSTS');
		await page.goto(at('nordlicht.start.localhost', '/calendar?view=month'));
		await expect(page).toHaveURL(
			at('app.start.localhost', '/enter/nordlicht?to=%2Fcalendar%3Fview%3Dmonth')
		);
		await expect(page.getByRole('heading', { name: 'Nordlicht Demo GmbH' })).toBeVisible();
		// An account is made by an invitation here, not by signing up.
		await expect(page.getByRole('link', { name: 'Kostenlos registrieren' })).toHaveCount(0);
		await signIn(page, SEED.member);
		await expect(page).toHaveURL(at('app.start.localhost', '/calendar?view=month'));
		// Signed in, nothing stands in between.
		await page.goto(at('nordlicht.start.localhost'));
		await expect(page).toHaveURL(at('app.start.localhost'));
		await settled(page);

		// The setup comes after the door; login() of an earlier test has skipped it.
		await sql('update users set onboarding_completed_at = null where email = $1', [
			SEED.orgadmin.email
		]);
		await page.context().clearCookies();
		await page.goto(at('nordlicht.start.localhost'));
		await signIn(page, SEED.orgadmin);
		await expect(page).toHaveURL(at('app.start.localhost', '/onboarding'));
		await page.getByRole('button', { name: 'Später einrichten' }).click();
		await expect(page).toHaveURL(at('app.start.localhost'));
		await page.goto(at('app.start.localhost', '/settings'));
		await expect(page.getByTestId('org-address')).toHaveText(
			at('nordlicht.start.localhost').slice(0, -1)
		);
	});

	test('makes its organisation the active one, unless a clock runs', async ({ browser }) => {
		const { page } = await register(browser, 'Tuer');
		const personal = (await frameData(page.request)).organization.slug as string;
		const nora = await freshPage(browser);
		await login(nora, SEED.orgadmin);
		const { link } = (await api(nora.request, 'people.createLink', { role: 'member' })).data;
		expect((await api(page.request, 'invites.accept', { token: link.token })).status).toBe(200);
		await page.goto('/');
		await expect(page.getByTestId('active-org')).toHaveText('Nordlicht Demo GmbH');

		await page.goto(`/enter/${personal}?to=/projects`);
		await expect(page).toHaveURL('/projects');
		await expect(page.getByTestId('active-org')).toHaveText('Persönlicher Arbeitsbereich');

		// And back; now the clock belongs to Nordlicht.
		await page.goto('/enter/nordlicht');
		await expect(page).toHaveURL('/');
		await expect(page.getByTestId('active-org')).toHaveText('Nordlicht Demo GmbH');
		const started = await api(page.request, 'timer.start', { projectId: 'p-7211' });
		expect(started.status).toBe(200);
		await page.goto(`/enter/${personal}`);
		await expect(page.getByTestId('door-refusal')).toContainText('Die Stoppuhr läuft noch');
		await page.getByRole('link', { name: 'Zur App' }).click();
		await expect(page.getByTestId('active-org')).toHaveText('Nordlicht Demo GmbH');
	});

	test('tells a stranger nothing but the name of a team', async ({ browser }) => {
		const { page, email } = await register(browser, 'Fremd');
		const personal = (await frameData(page.request)).organization.slug as string;
		await page.goto('/enter/nordlicht');
		await expect(page.getByTestId('door-refusal')).toContainText(email);
		await page.getByRole('button', { name: 'Mit einem anderen Konto anmelden' }).click();
		// Signed out, the same address shows the sign-in.
		await expect(page.getByRole('heading', { name: 'Anmelden', exact: true })).toBeVisible();
		await expect(page.getByRole('heading', { name: /Nordlicht/ })).toBeVisible();
		// A person's space and an address nobody has look the same.
		for (const slug of [personal, 'gibt-es-nicht']) {
			await page.goto(`/enter/${slug}?to=//evil.test`);
			await expect(page.getByRole('heading', { level: 1 })).toHaveText(
				'Schön, dass du wieder da bist.'
			);
			await expect(page.getByRole('heading', { name: 'Anmelden', exact: true })).toBeVisible();
		}
		// Nor does the address lead out of the app.
		await signIn(page, { email, password: 'password123' });
		await expect(page.getByTestId('door-refusal')).toBeVisible();
		await page.goto(`/enter/${personal}?to=//evil.test`);
		await expect(page).toHaveURL('/');
	});
});
