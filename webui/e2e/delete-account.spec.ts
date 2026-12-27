import { test, expect, type Page } from '@playwright/test';
import { api, frameData, freshPage, register, settled } from './helpers';

/** People delete their account themselves (specs/026). */

test.describe.configure({ timeout: 90_000 });

async function ok(call: ReturnType<typeof api>) {
	const { status, data, error } = await call;
	expect(status, error?.message).toBe(200);
	return data;
}

async function openDialog(page: Page) {
	await page.goto('/profile');
	await settled(page);
	await page.getByTestId('delete-account').getByRole('button').click();
	return page.getByRole('dialog');
}

test('an account goes, the team keeps its hours', async ({ browser }) => {
	const { page: mara, email } = await register(browser, 'Mara');
	const { page: gast, email: guest } = await register(browser, 'Gast');
	const team = `Werkbank ${Date.now()}`;
	await ok(api(mara.request, 'signUp.createOrganization', { name: team }));
	const { invite } = await ok(
		api(mara.request, 'people.inviteMember', { email: guest, role: 'member' })
	);
	await ok(api(gast.request, 'invites.accept', { token: invite.token }));

	// The only org admin of somebody else has to name another one first.
	let dialog = await openDialog(mara);
	await expect(dialog).toContainText('keinen Org-Admin mehr');
	await expect(dialog).toContainText(team);
	await expect(dialog.getByRole('button', { name: 'Endgültig löschen' })).toHaveCount(0);

	const { currentUser: other } = await frameData(gast.request);
	await ok(api(mara.request, 'people.setMemberRole', { userId: other.id, role: 'orgadmin' }));
	const project = { title: 'Regal', status: 'active', budgetHours: 0, billable: true };
	await ok(api(mara.request, 'projects.create', { ...project, description: '' }));
	const { projects } = await frameData(mara.request);
	await ok(api(mara.request, 'entries.create', { projectId: projects[0].id, durationSec: 600 }));

	dialog = await openDialog(mara);
	await expect(dialog.getByTestId('deleted-orgs')).toContainText('Persönlicher Arbeitsbereich');
	await expect(dialog.getByTestId('deleted-orgs')).not.toContainText(team);
	await expect(dialog.getByTestId('kept-orgs')).toContainText(team);
	await dialog.getByLabel('Dein Passwort').fill('falsch');
	await dialog.getByRole('button', { name: 'Endgültig löschen' }).click();
	await expect(dialog).toContainText('Das Passwort stimmt nicht.');
	await dialog.getByLabel('Dein Passwort').fill('password123');
	await dialog.getByRole('button', { name: 'Endgültig löschen' }).click();

	await expect(mara).toHaveURL(/\/login\?deleted/);
	await expect(mara.getByRole('status')).toHaveText('Dein Konto ist gelöscht.');
	const again = await api(mara.request, 'session.signIn', { email, password: 'password123' });
	expect(again.status).not.toBe(200);

	// Her name stays with the team, her address does not.
	const { people } = await ok(api(gast.request, 'people.listPeople'));
	const left = people.find((p: { firstName: string }) => p.firstName === 'Mara');
	expect(left).toMatchObject({ lastName: 'Test' });
	expect(JSON.stringify(people)).not.toContain(email);

	const back = await freshPage(browser);
	const account = { firstName: 'Mara', lastName: 'Neu', email, password: 'password123' };
	await back.goto('/login');
	await ok(api(back.request, 'signUp.signUp', account));
	for (const page of [mara, gast, back]) await page.context().close();
});
