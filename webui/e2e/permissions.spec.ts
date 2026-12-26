import { test, expect, type Browser } from '@playwright/test';
import { sql } from './db';
import { SEED, api, frameData, login, settled } from './helpers';

const PASSWORD = 'geheim-12345';

type Member = { person: { id: string; email: string } };

async function freshPage(browser: Browser) {
	const context = await browser.newContext({ locale: 'de-DE' });
	return context.newPage();
}

test.describe('Permissions for writing actions', () => {
	test('admin and settings actions require the matching role', async ({ page, request }) => {
		const stamp = Date.now();
		const superadmin = {
			email: `evil-${stamp}@example.com`,
			username: `evil${stamp}`,
			firstName: 'Eve',
			lastName: 'Vil',
			password: PASSWORD,
			isSuperadmin: true,
			orgId: ''
		};

		expect((await api(request, 'admin.createUser', superadmin)).status).toBe(401);

		await login(page, SEED.member);
		const asMember = (path: string, input: Record<string, unknown>) =>
			api(page.request, path, input);
		expect((await asMember('admin.createUser', superadmin)).status).toBe(403);
		expect(
			(await asMember('people.setMemberRole', { userId: 'u-kai', role: 'orgadmin' })).status
		).toBe(403);
		expect(
			(await asMember('organization.updateGeneral', { name: 'Gekapert', slug: 'gekapert' })).status
		).toBe(403);
	});

	test('org admins change only members of their own organisation', async ({ page, browser }) => {
		await login(page, SEED.orgadmin);
		// Another organisation's account: the password stays.
		await api(page.request, 'people.resetPassword', {
			userId: 'usr-superadmin',
			password: 'uebernommen-123'
		});
		// Roles outside orgadmin/member are not handed out: a number the contract has
		// no name for is a plain member.
		await api(page.request, 'people.setMemberRole', { userId: 'u-kai', role: 99 });
		const [kept] = await sql(`select role from memberships where user_id = 'u-kai'`);
		expect(kept.role).toBe('member');

		const admin = await freshPage(browser);
		await login(admin, SEED.superadmin);
		await expect(admin).toHaveURL(/\/admin/);

		const kai = await freshPage(browser);
		await login(kai, SEED.member);
		await expect(kai).not.toHaveURL(/\/admin/);
	});
});

test.describe('Deleting', () => {
	test('bookings stay: a project only without bookings, customer and activity any time', async ({
		page
	}) => {
		await page.goto('/login');
		const registered = await api(page.request, 'signUp.signUp', {
			firstName: 'Lotte',
			lastName: 'Löscher',
			email: `loesch-${Date.now()}@example.com`,
			password: PASSWORD
		});
		expect(registered.status).toBe(200);

		const { customerId } = (
			await api(page.request, 'onboarding.saveCustomer', { name: 'Löschtest GmbH' })
		).data;
		const { projectId } = (
			await api(page.request, 'onboarding.saveProject', {
				title: 'Löschtest',
				customerId
			})
		).data;
		const { id: activityId } = (
			await api(page.request, 'onboarding.addActivity', { name: 'Löschtätigkeit' })
		).data;
		const entry = await api(page.request, 'entries.create', {
			projectId,
			activityId,
			durationSec: 600,
			description: 'bleibt'
		});
		expect(entry.status).toBe(200);

		const refused = await api(page.request, 'projects.delete', { id: projectId });
		expect(refused.status).not.toBe(200);
		expect(refused.status).toBe(409);
		expect(refused.error?.message).toContain('Buchungen');

		// The booking keeps its project; activity and customer references are cleared.
		const activity = await api(page.request, 'activities.delete', {
			id: activityId
		});
		expect(activity.status).toBe(200);
		const customer = await api(page.request, 'customers.delete', { id: customerId });
		expect(customer.status).toBe(200);

		// Once the booking is gone, the project can go too.
		expect((await api(page.request, 'entries.delete', { id: entry.data.id })).status).toBe(200);
		const deleted = await api(page.request, 'projects.delete', { id: projectId });
		expect(deleted.status).toBe(200);
	});

	test('removing a member ends the membership; account and bookings stay', async ({
		page,
		browser
	}) => {
		const stamp = Date.now();
		const email = `geht-${stamp}@example.com`;
		await login(page, SEED.orgadmin);
		const created = await api(page.request, 'people.createMember', {
			email,
			username: `geht${stamp}`,
			firstName: 'Gerd',
			lastName: 'Geht',
			jobTitle: '',
			password: PASSWORD,
			role: 'member'
		});
		expect(created.status).toBe(200);
		const { members } = (await api(page.request, 'people.listMembers')).data;
		const userId = members.find((m: Member) => m.person.email === email).person.id as string;

		// The member books time.
		const member = await freshPage(browser);
		await login(member, { email, password: PASSWORD });
		const entry = await api(member.request, 'entries.create', {
			projectId: 'p-7211',
			durationSec: 900,
			description: 'Gebucht'
		});
		expect(entry.status).toBe(200);

		const removed = await api(page.request, 'people.removeMember', { userId });
		expect(removed.status).toBe(200);

		// No longer a member, but still in the people list because of the booking (plan E4).
		const after = (await api(page.request, 'people.listMembers')).data;
		expect(after.members.some((m: Member) => m.person.id === userId)).toBe(false);
		const layout = await frameData(page.request);
		const person = layout.users.find((u: { id: string }) => u.id === userId);
		expect(person?.isMember).toBe(false);

		// The account still exists and lands on the no-organisation page (O8).
		await member.goto('/');
		await expect(member).toHaveURL(/\/no-organization/);
		// Its entry is no longer reachable from another organisation's context.
		const refused = await api(member.request, 'entries.delete', {
			id: entry.data.id
		});
		expect(refused.status).toBe(404);
	});

	test('the superadmin deletes an organisation with its data and bookings', async ({
		page,
		browser
	}) => {
		const email = `org-${Date.now()}@example.com`;
		const owner = await freshPage(browser);
		await owner.goto('/login');
		await api(owner.request, 'signUp.signUp', {
			firstName: 'Olaf',
			lastName: 'Org',
			email,
			password: PASSWORD
		});
		const { customerId } = (
			await api(owner.request, 'onboarding.saveCustomer', { name: 'Weg GmbH' })
		).data;
		const { projectId } = (
			await api(owner.request, 'onboarding.saveProject', { title: 'Weg', customerId })
		).data;
		expect(
			(await api(owner.request, 'entries.create', { projectId, durationSec: 300 })).status
		).toBe(200);

		await login(page, SEED.superadmin);
		const { users } = (await api(page.request, 'admin.listUsers')).data;
		const orgId = users.find((u: { email: string }) => u.email === email).orgId as string;
		const deleted = await api(page.request, 'admin.deleteOrg', {
			id: orgId
		});
		expect(deleted.status).toBe(200);

		const after = (await api(page.request, 'admin.listUsers')).data;
		expect(after.users.some((u: { email: string }) => u.email === email)).toBe(false);
	});

	test('the confirmation dialog posts the delete action, cancel keeps the row', async ({
		page
	}) => {
		await login(page, SEED.orgadmin);
		const name = `Löschbar ${Date.now()}`;
		const created = await api(page.request, 'activities.create', {
			name,
			color: '#2E7D5B'
		});
		expect(created.status).toBe(200);

		await page.goto('/settings/activities');
		await settled(page);
		const card = page.locator('.activity-card').filter({ hasText: name });
		const confirm = page.getByRole('alertdialog');
		// Retry: a click before hydration goes nowhere.
		await expect(async () => {
			await card.getByTitle('Löschen').click();
			await expect(confirm).toBeVisible({ timeout: 1000 });
		}).toPass({ timeout: 10_000 });
		await confirm.getByRole('button', { name: 'Abbrechen' }).click();
		await expect(confirm).toHaveCount(0);
		await expect(card).toHaveCount(1);

		await card.getByTitle('Löschen').click();
		await page.getByRole('alertdialog').getByRole('button', { name: 'Löschen' }).click();
		await expect(page.getByRole('alertdialog')).toHaveCount(0);
		await expect(card).toHaveCount(0);
	});
});
