import { test, expect, type APIRequestContext, type Page } from '@playwright/test';
import { sql } from './db';
import { SEED, api, frameData, freshPage, login, register, settled, setPlatform } from './helpers';

/**
 * Locking an account (specs/017): a platform admin signs a person out
 * everywhere and refuses them until unlocked; nothing of theirs is touched.
 */

const LOCKED = 'Dieses Konto ist gesperrt.';

async function signedIn(page: Page): Promise<boolean> {
	return (await api(page.request, 'timer.get')).status === 200;
}

/** HTTP status of an MCP call with this key: 200, or 401 when it may not act. */
async function mcpStatus(request: APIRequestContext, key: string): Promise<number> {
	const res = await request.post('/mcp', {
		headers: {
			'content-type': 'application/json',
			accept: 'application/json, text/event-stream',
			'mcp-protocol-version': '2025-06-18',
			authorization: `Bearer ${key}`
		},
		data: { jsonrpc: '2.0', id: 1, method: 'tools/list', params: {} }
	});
	return res.status();
}

async function submitLogin(page: Page, email: string, password: string) {
	await page.goto('/login');
	await settled(page);
	await page.fill('input[name="email"]', email);
	await page.fill('input[name="password"]', password);
	await page.click('button[type="submit"]');
}

test.describe('Locking accounts (specs/017)', () => {
	test('a locked person loses sessions, live stream and API key at once', async ({
		page,
		browser
	}) => {
		await login(page, SEED.superadmin);
		const settings = await setPlatform(page.request, { mcpEnabled: true });
		expect(settings.status).toBe(200);

		// A person with a running timer, an API key and an open page.
		const { page: person, email } = await register(browser, 'Sperre');
		const [{ id, org_id: orgId }] = await sql('select id, org_id from users where email = $1', [
			email
		]);
		await api(person.request, 'projects.create', {
			title: 'Gesperrt',
			status: 'active',
			budgetHours: 0,
			billable: true,
			description: ''
		});
		const { projects } = await frameData(person.request);
		await api(person.request, 'timer.start', { projectId: projects[0].id });
		const created = await api(person.request, 'apiKeys.create', {
			name: 'Sperre',
			orgId,
			scopes: ['describe'],
			writeWindowDays: 14,
			expiresInDays: 30
		});
		expect(created.status).toBe(200);
		const key = created.data.key as string;
		expect(await mcpStatus(page.request, key)).toBe(200);
		await person.goto('/');
		await settled(person);
		const mine = async () => ({
			timer: await sql('select * from active_timers where user_id = $1', [id]),
			memberships: await sql('select * from memberships where user_id = $1', [id]),
			keys: await sql('select id, revoked_at from api_keys where user_id = $1 order by id', [id])
		});
		const before = await mine();
		expect(before.timer[0].state).toBe('running');

		await page.goto('/admin/users');
		await settled(page);
		const row = page.getByRole('row').filter({ hasText: email });
		await row.getByRole('button', { name: 'Sperren', exact: true }).click();
		const confirm = page.getByRole('alertdialog');
		await expect(confirm).toContainText('Konto von Sperre Test sperren?');
		await expect(confirm).toContainText('Die Sperre hält sie nicht an.');
		await confirm.getByRole('button', { name: 'Sperren' }).click();
		await expect(page.getByTestId(`locked-${email}`)).toBeVisible();

		// The open page leaves by itself; cookie and key are refused.
		await expect(person).toHaveURL(/\/login/);
		expect(await signedIn(person)).toBe(false);
		expect(await sql('select 1 from sessions where user_id = $1', [id])).toHaveLength(0);
		expect(await mcpStatus(page.request, key)).toBe(401);
		expect(await mine()).toEqual(before);

		// Only the right password learns that the account is locked.
		await submitLogin(person, email, 'falsch-falsch');
		await expect(person.getByText('Ungültige Anmeldedaten.')).toBeVisible();
		await expect(person.getByText(LOCKED)).toHaveCount(0);
		await submitLogin(person, email, 'password123');
		await expect(person.getByText(LOCKED)).toBeVisible();
		expect(await signedIn(person)).toBe(false);

		await row.getByRole('button', { name: 'Entsperren' }).click();
		await expect(page.getByTestId(`locked-${email}`)).toHaveCount(0);
		await submitLogin(person, email, 'password123');
		await expect(person).not.toHaveURL(/\/login/);
		expect(await signedIn(person)).toBe(true);
		expect(await mcpStatus(page.request, key)).toBe(200);
		expect(await mine()).toEqual(before);
		await person.context().close();
	});

	test('a sign-in at the moment of locking leaves no session behind', async ({ page, browser }) => {
		await login(page, SEED.superadmin);
		const { page: person, email } = await register(browser, 'Wettlauf');
		const [{ id }] = await sql('select id from users where email = $1', [email]);
		await Promise.all([
			...Array.from({ length: 6 }, () =>
				api(person.request, 'session.signIn', { email, password: 'password123' })
			),
			page.waitForTimeout(60).then(() => api(page.request, 'admin.lockUser', { id }))
		]);
		expect(await sql('select 1 from sessions where user_id = $1', [id])).toHaveLength(0);
		await api(page.request, 'admin.unlockUser', { id });
		expect(await signedIn(person)).toBe(false);
		await person.context().close();
	});

	test('only platform admins lock, not themselves, and one of them stays', async ({
		page,
		browser
	}) => {
		const member = await freshPage(browser);
		await login(member, SEED.member);
		expect((await api(member.request, 'admin.lockUser', { id: 'u-nora' })).status).toBe(403);
		expect((await api(member.request, 'admin.unlockUser', { id: 'u-nora' })).status).toBe(403);
		await member.context().close();

		await login(page, SEED.superadmin);
		const [seed] = await sql('select id from users where email = $1', [SEED.superadmin.email]);
		const own = await api(page.request, 'admin.lockUser', { id: seed.id });
		expect(own.status).toBe(400);
		const unknown = await api(page.request, 'admin.lockUser', {
			id: 'gibt-es-nicht'
		});
		expect(unknown.status).toBe(404);

		// A second platform admin locks the first one and is then the last.
		const email = `zweite-${Date.now()}@example.com`;
		const created = await api(page.request, 'admin.createUser', {
			email,
			username: email.split('@')[0],
			firstName: 'Zoe',
			lastName: 'Zweite',
			password: 'password123',
			isSuperadmin: true
		});
		expect(created.status).toBe(200);
		const [second] = await sql('select id from users where email = $1', [email]);
		const zoe = await freshPage(browser);
		await login(zoe, { email, password: 'password123' });
		try {
			const locked = await api(zoe.request, 'admin.lockUser', { id: seed.id });
			expect(locked.status).toBe(200);
			expect(await signedIn(page)).toBe(false);
			// A locked admin does not count as one who could still help.
			const revoke = await api(zoe.request, 'admin.setSuperadmin', {
				id: second.id,
				value: ''
			});
			expect(revoke.status).toBe(409);
			const unlocked = await api(zoe.request, 'admin.unlockUser', { id: seed.id });
			expect(unlocked.status).toBe(200);
		} finally {
			await sql('update users set disabled_at = null where id = $1', [seed.id]);
			await sql('delete from users where id = $1', [second.id]);
		}
		await zoe.context().close();
	});
});
