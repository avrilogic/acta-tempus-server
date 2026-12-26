import { test, expect, type Page } from '@playwright/test';
import { sql } from './db';
import { SEED, api, frameData, freshPage, login, register, settled } from './helpers';

/**
 * What stays in memory while people move through the app (lib/frame.ts): it
 * must not show an old state, nor another person's.
 */

/** Opens a page by the navigation on the left, without loading the app anew. */
async function open(page: Page, href: string) {
	await page.locator(`nav a[href="${href}"], aside a[href="${href}"]`).first().click();
	await expect(page).toHaveURL(href);
	await settled(page);
}

test.describe('The frame of the pages', () => {
	test('a page caught between two versions loads again by itself', async ({ page }) => {
		// The page comes from one version, its files from the other: they are missing.
		let loads = 0;
		page.on('request', (r) => {
			if (r.isNavigationRequest()) loads++;
		});
		await page.route('**/_app/immutable/entry/app.*.js', (route) =>
			loads === 1 ? route.fulfill({ status: 404, body: 'not found' }) : route.continue()
		);
		await page.goto('/login');
		await expect(page.locator('input[name="email"]')).toBeVisible();
		expect(loads).toBe(2);
	});

	test('the bell keeps its count from page to page', async ({ page, browser }) => {
		await login(page);
		const { page: guest, email } = await register(browser, 'Bella');
		await guest.goto('/');
		await settled(guest);
		const count = guest.getByTestId('notification-count');
		await expect(count).toHaveCount(0);

		expect((await api(page.request, 'people.inviteMember', { email, role: 'member' })).status).toBe(
			200
		);
		await expect(count).toHaveText('1');
		await open(guest, '/projects');
		await expect(count).toHaveText('1');

		await guest.getByTestId('notification-bell').click();
		await guest.getByRole('button', { name: 'Alle gelesen' }).click();
		await expect(count).toHaveCount(0);
		await guest.keyboard.press('Escape');
		await open(guest, '/customers');
		await expect(count).toHaveCount(0);
		await guest.context().close();
	});

	test('what others change arrives behind the next page', async ({ browser }) => {
		const member = await freshPage(browser);
		await member.clock.install();
		await login(member, SEED.member);

		const { organization } = await frameData(member.request);
		await sql('update organizations set name = $1 where id = $2', [
			'Nordlicht Neu',
			organization.id
		]);
		try {
			await open(member, '/reports');
			await expect(member.locator('.page__sub')).toHaveText(organization.name);
			await member.clock.fastForward(31_000);
			await open(member, '/projects');
			await open(member, '/reports');
			await expect(member.locator('.page__sub')).toHaveText('Nordlicht Neu');
		} finally {
			await sql('update organizations set name = $1 where id = $2', [
				organization.name,
				organization.id
			]);
		}
		await member.context().close();
	});

	test('the sign-in page: past it with a session, in the last language without', async ({
		browser
	}) => {
		const { page, email } = await register(browser, 'Lena');
		await sql("update users set locale = 'en' where email = $1", [email]);
		await page.goto('/login?redirectTo=%2Fcustomers');
		await expect(page).toHaveURL('/customers');
		await expect(page.locator('html')).toHaveAttribute('lang', 'en');

		await page.getByTestId('user-menu').click();
		await page.getByRole('menuitem', { name: 'Log out' }).click();
		await expect(page).toHaveURL('/login');
		await expect(page.getByRole('heading', { name: 'Log in' })).toBeVisible();
		await page.context().close();
	});

	test('the setup goes back and on without making anything twice', async ({ page }) => {
		await page.goto('/register');
		await page.getByRole('button', { name: 'Nur für mich' }).click();
		await page.fill('input[name="firstName"]', 'Wanda');
		await page.fill('input[name="lastName"]', 'Weiter');
		await page.fill('input[name="email"]', `wanda-${Date.now()}@example.com`);
		await page.fill('input[name="password"]', 'geheim-12345');
		await page.click('button[type="submit"]');
		await expect(page).toHaveURL(/\/onboarding/);

		const next = page.getByRole('button', { name: 'Weiter' });
		await page.getByRole('button', { name: "Los geht's" }).click();
		await next.click();
		await page.fill('input[name="name"]', 'Muster GmbH');
		await next.click();
		await page.fill('input[name="title"]', 'Website');
		await page.getByRole('button', { name: 'Zurück' }).click();
		await next.click();
		await page.fill('input[name="title"]', 'Website');
		await next.click();
		await expect(page.getByText('Wie viele Stunden pro Woche')).toBeVisible();

		// After a reload the forms are empty: what there is, is enough.
		await page.reload();
		await page.getByRole('button', { name: "Los geht's" }).click();
		for (let step = 0; step < 3; step++) await next.click();
		await expect(page.getByText('Wie viele Stunden pro Woche')).toBeVisible();

		const { customers, projects, currentUser } = await frameData(page.request);
		expect(customers).toHaveLength(1);
		expect(projects).toHaveLength(1);
		expect(projects[0].lead).toBe(currentUser.id);
	});
});
