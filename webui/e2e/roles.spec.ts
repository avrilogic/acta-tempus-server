import { test, expect, type Browser, type Page } from '@playwright/test';
import { SEED, api, login } from './helpers';

/**
 * One account can hold the platform role and an organisation role at once
 * (docu/feat/multi-role). The tests grant the platform role to seed users and
 * revoke it again, so the seed stays as it was.
 */

async function freshPage(browser: Browser) {
	const context = await browser.newContext({ locale: 'de-DE' });
	return context.newPage();
}

async function setSuperadmin(admin: Page, userId: string, grant: boolean) {
	return api(admin.request, 'admin.setSuperadmin', {
		id: userId,
		value: grant ? 'on' : ''
	});
}

test.describe('Multiple roles', () => {
	test('an org admin with the platform role tracks time and reaches /admin', async ({
		page,
		browser
	}) => {
		await login(page, SEED.superadmin);
		expect((await setSuperadmin(page, 'u-nora', true)).status).toBe(200);
		try {
			const nora = await freshPage(browser);
			await login(nora, SEED.orgadmin);
			// Lands in the app, not in the admin area …
			await expect(nora).toHaveURL(/\/$/);
			await expect(nora.getByText('Heutige Buchungen')).toBeVisible();
			// … with the admin section in the navigation.
			await expect(nora.locator('nav, aside').getByRole('link', { name: 'Nutzer' })).toBeVisible();

			// Organisation and platform abilities with one login.
			const entry = await api(nora.request, 'entries.create', {
				projectId: 'p-7211',
				durationSec: 600,
				description: 'Mehrere Rollen'
			});
			expect(entry.status).toBe(200);
			const preview = await api(nora.request, 'holidays.preview', { regionId: 'none' });
			expect(preview.status).not.toBe(403);
			await api(nora.request, 'entries.delete', { id: entry.data.id });

			await nora.goto('/admin/users');
			await expect(nora.getByTestId('roles-nora@example.com')).toContainText('Org-Admin');
			await expect(nora.getByTestId('roles-nora@example.com')).toContainText('Superadmin');
			await nora.goto('/profile');
			await expect(nora.getByText('Org-Admin · Superadmin')).toBeVisible();
		} finally {
			expect((await setSuperadmin(page, 'u-nora', false)).status).toBe(200);
		}

		// Without the platform role the admin procedures are closed again.
		const nora = await freshPage(browser);
		await login(nora, SEED.orgadmin);
		const preview = await api(nora.request, 'holidays.preview', { regionId: 'none' });
		expect(preview.status).toBe(403);
	});

	test('a platform admin without an organisation sees only the admin area', async ({ page }) => {
		await login(page, SEED.superadmin);
		await expect(page).toHaveURL(/\/admin/);
		await expect(page.getByRole('link', { name: 'Heute' })).toHaveCount(0);

		// Organisation abilities need an organisation.
		const entry = await api(page.request, 'entries.create', {
			projectId: 'p-7211',
			durationSec: 600
		});
		expect(entry.status).toBe(403);
	});

	test('only platform admins grant the role, and the last one keeps it', async ({
		page,
		browser
	}) => {
		const member = await freshPage(browser);
		await login(member, SEED.member);
		expect((await setSuperadmin(member, 'u-kai', true)).status).toBe(403);

		await login(page, SEED.superadmin);
		const self = await setSuperadmin(page, 'usr-superadmin', false);
		expect(self.status).toBe(409);
		expect(self.error?.message).toContain('letzte Superadmin');
	});

	test('an org admin cannot change a platform admin of the same organisation', async ({
		page,
		browser
	}) => {
		await login(page, SEED.superadmin);
		expect((await setSuperadmin(page, 'u-kai', true)).status).toBe(200);
		try {
			const nora = await freshPage(browser);
			await login(nora, SEED.orgadmin);
			const reset = await api(nora.request, 'people.resetPassword', {
				userId: 'u-kai',
				password: 'uebernommen-123'
			});
			expect(reset.status).toBe(403);
			const role = await api(nora.request, 'people.setMemberRole', {
				userId: 'u-kai',
				role: 'member'
			});
			expect(role.status).toBe(403);

			// Kai's password still works.
			const kai = await freshPage(browser);
			await login(kai, SEED.member);
			await expect(kai).not.toHaveURL(/\/login/);
		} finally {
			expect((await setSuperadmin(page, 'u-kai', false)).status).toBe(200);
		}
	});
});
