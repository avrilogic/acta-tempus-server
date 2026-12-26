import { test, expect, type Page } from '@playwright/test';
import { SEED, api, freshPage, frameData, login, register, setPlatform, settled } from './helpers';

/** Organisations that sign themselves up, their seats, and codes by mail (specs/023). */

const PASSWORD = 'geheim-12345';

async function fillPerson(page: Page, name: string, email: string) {
	await page.fill('input[name="firstName"]', name);
	await page.fill('input[name="lastName"]', 'Test');
	await page.fill('input[name="email"]', email);
	await page.fill('input[name="password"]', PASSWORD);
}

test.describe('Organisations', () => {
	test.afterEach(async ({ browser }) => {
		const admin = await freshPage(browser);
		await login(admin, SEED.superadmin);
		await setPlatform(admin.request);
		await admin.context().close();
	});

	test('a team signs up, sees its seats and fills them', async ({ page, browser }) => {
		const admin = await freshPage(browser);
		await login(admin, SEED.superadmin);
		expect((await setPlatform(admin.request, { orgSeats: 5 })).status).toBe(200);

		const stamp = Date.now();
		await page.goto('/register');
		await expect(page.getByRole('heading', { level: 1 })).toHaveText(
			'Fünf Plätze für euer Team. Kostenlos.'
		);
		// A taken address gets a number, and typed it is refused at once.
		await page.fill('input[name="orgName"]', 'Nordlicht');
		await expect(page.getByTestId('new-address')).toContainText('nordlicht-2');
		await page.fill('input[name="orgName"]', `Müller & Söhne ${stamp}`);
		await expect(page.getByTestId('new-address')).toContainText(`mueller-soehne-${stamp}`);
		await page.getByRole('button', { name: 'ändern' }).click();
		await page.fill('input[name="orgSlug"]', 'nordlicht');
		await expect(page.getByText('Diese Adresse ist schon vergeben')).toBeVisible();
		await page.fill('input[name="orgSlug"]', 'Nordlicht!');
		await expect(page.getByText(/Kleinbuchstaben/)).toBeVisible();
		await page.fill('input[name="orgSlug"]', `mueller-${stamp}`);
		await fillPerson(page, 'Mara', `mara-${stamp}@example.com`);
		await expect(page.getByTestId('week-sheet')).toContainText(`Müller & Söhne ${stamp}`);
		await expect(page.getByTestId('week-sheet')).toContainText('1 von 5 Plätzen');
		await page.getByRole('button', { name: 'Organisation anlegen' }).click();
		await expect(page).toHaveURL(/\/onboarding/);

		await api(page.request, 'onboarding.skip');
		const { organization, currentUser } = await frameData(page.request);
		expect(organization).toMatchObject({ slug: `mueller-${stamp}`, kind: 'team' });
		expect(currentUser.role).toBe('orgadmin');
		await page.goto('/settings/users');
		await expect(page.getByTestId('seats')).toContainText('1 von 5 Plätzen belegt');
		await expect(page.getByTestId('free-seat')).toHaveCount(4);
		await page.getByTestId('free-seat').first().getByRole('button', { name: 'Einladen' }).click();
		await expect(page.getByRole('dialog')).toBeVisible();

		const invite = (n: number) =>
			api(page.request, 'people.inviteMember', {
				email: `gast${n}-${stamp}@example.com`,
				role: 'member'
			});
		for (const n of [1, 2, 3, 4]) expect((await invite(n)).status).toBe(200);
		expect((await invite(5)).status).toBe(409);
		await page.reload();
		await expect(page.getByTestId('seats-full')).toBeVisible();
		await expect(page.getByTestId('free-seat')).toHaveCount(0);
		await expect(page.getByRole('button', { name: 'Einladen' })).toBeDisabled();

		// One more for this organisation alone.
		await admin.goto(`/admin/organizations/${organization.id}`);
		const seats = admin.getByTestId('org-seats');
		await expect(seats).toContainText('5 von 5 belegt');
		await seats.locator('input').fill('6');
		await seats.getByRole('button', { name: 'Speichern' }).click();
		await expect(seats).toContainText('5 von 6 belegt');
		expect((await invite(5)).status).toBe(200);
	});

	test('somebody with an account makes a further one', async ({ browser }) => {
		const { page } = await register(browser, 'Gruender');
		const name = `Zweitwerk ${Date.now()}`;
		await page.goto('/profile/organizations');
		await settled(page);
		await page.getByRole('button', { name: 'Organisation anlegen' }).click();
		const dialog = page.getByRole('dialog');
		await dialog.locator('input[name="orgName"]').fill(name);
		await dialog.getByRole('button', { name: 'Anlegen' }).click();
		await expect(page).toHaveURL('/settings/users');
		await expect(page.getByTestId('active-org')).toHaveText(name);
		await expect(page.getByTestId('seats')).toHaveText('1 Mitglied(er)');
	});

	test('the sign-in leads to the door of an organisation', async ({ page }) => {
		await page.goto('/login');
		const finder = page.getByTestId('org-finder');
		await finder.locator('input').fill('http://localhost:4173/enter/Nordlicht');
		await finder.getByRole('button', { name: 'Weiter' }).click();
		await expect(page).toHaveURL('/enter/nordlicht');
		await expect(page.getByRole('heading', { name: 'Nordlicht Demo GmbH' })).toBeVisible();
	});
});

/** The tested program sends no mail: these answers are what one that does says. */
test.describe('Codes by mail', () => {
	const answer = (page: Page, method: string, ...message: number[]) =>
		page.route(`**/*.${method}`, (route) =>
			route.fulfill({ contentType: 'application/proto', body: Buffer.from(message) })
		);

	test('a sign-up waits for its code', async ({ page }) => {
		const email = `lena-${Date.now()}@example.com`;
		await answer(page, 'SignUpService/SignUp', 0x08, 1); // code_sent
		await page.goto('/register');
		await page.getByRole('button', { name: 'Nur für mich' }).click();
		await fillPerson(page, 'Lena', email);
		await page.getByRole('button', { name: 'Konto erstellen' }).click();
		await expect(page.getByText(`Wir haben einen Code an ${email} geschickt.`)).toBeVisible();
		const done = page.getByRole('button', { name: 'Konto erstellen' });
		await expect(done).toBeDisabled();
		await page.getByRole('button', { name: 'Neuen Code schicken' }).click();
		await expect(page.getByText('Ein neuer Code ist unterwegs.')).toBeVisible();
		// What was typed is still there.
		await page.getByRole('button', { name: 'Angaben ändern' }).click();
		await expect(page.locator('input[name="email"]')).toHaveValue(email);
		await page.getByRole('button', { name: 'Konto erstellen' }).click();
		await page.fill('input[name="code"]', '1234 5678');
		await page.unroute('**/*.SignUpService/SignUp');
		await done.click();
		await expect(page).toHaveURL(/\/onboarding/);
	});

	test('a forgotten password is replaced and signs in', async ({ page }) => {
		await page.goto('/login');
		await expect(page.getByRole('link', { name: 'Passwort vergessen?' })).toHaveCount(0);
		await page.goto('/forgot-password');
		await expect(page).toHaveURL('/login');

		await answer(page, 'SignUpService/Status', 0x10, 1); // sends_mail
		await answer(page, 'SessionService/RequestPasswordCode');
		await answer(page, 'SessionService/SetPasswordByCode');
		await page.reload();
		await page.getByRole('link', { name: 'Passwort vergessen?' }).click();
		await expect(page.getByRole('heading', { name: 'Passwort vergessen' })).toBeVisible();
		await page.fill('input[name="email"]', SEED.member.email);
		await page.getByRole('button', { name: 'Code schicken' }).click();
		await page.fill('input[name="code"]', '12345678');
		await page.fill('input[name="password"]', SEED.member.password);
		await page.getByRole('button', { name: 'Speichern und anmelden' }).click();
		await expect(page).toHaveURL('/');
	});
});
