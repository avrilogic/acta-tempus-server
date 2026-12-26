import { createHash, randomBytes } from 'node:crypto';
import { readFileSync, readdirSync } from 'node:fs';
import { test, expect, type Browser, type Page } from '@playwright/test';
import pg from 'pg';
import { ON_SQLITE, sql } from './db';
import { SEED, api, frameData, freshPage, login, register, settled } from './helpers';

/**
 * Sign-in sessions: the database holds only the SHA-256 of the token, sessions
 * from before migration 0013 go on, and a new password ends the others.
 */

const COOKIE = 'session_token';
const MIGRATIONS = '../backend/crates/platform/migrations';
const HOUR = 60 * 60 * 1000;

const newSessionToken = () => randomBytes(32).toString('hex');
/** `sessions.id` of a token, as platform/src/session.rs and migration 0013 compute it. */
const sessionIdOf = (token: string) => createHash('sha256').update(token, 'utf8').digest('hex');

async function tokenOf(page: Page): Promise<string> {
	const cookie = (await page.context().cookies()).find((c) => c.name === COOKIE);
	expect(cookie, 'signed in').toBeTruthy();
	return cookie!.value;
}

/** Signed in as the server sees it: only a session may read the timer. */
async function signedIn(page: Page): Promise<boolean> {
	const { status } = await api(page.request, 'timer.get');
	expect([200, 401]).toContain(status);
	return status === 200;
}

/** The same account on a second device, signed in with its password. */
async function secondDevice(browser: Browser, email: string, password: string) {
	const page = await freshPage(browser);
	await page.goto('/login');
	const res = await api(page.request, 'session.signIn', { email, password });
	expect(res.status).toBe(200);
	return page;
}

async function withCookie(browser: Browser, origin: string, value: string) {
	const page = await freshPage(browser);
	await page.context().addCookies([{ name: COOKIE, value, url: origin, httpOnly: true }]);
	return page;
}

test.describe('Sign-in sessions', () => {
	test('the database holds no usable token', async ({ page, browser, baseURL }) => {
		await login(page);
		const token = await tokenOf(page);

		// No column of the row holds the cookie's value, only its hash.
		const rows = await sql('select * from sessions');
		expect(JSON.stringify(rows)).not.toContain(token);
		const [own] = await sql('select id from sessions where id = $1', [sessionIdOf(token)]);
		expect(own).toBeTruthy();

		// Whoever reads the table cannot sign in with what is there.
		const thief = await withCookie(browser, baseURL!, own.id);
		expect(await signedIn(thief)).toBe(false);
		await thief.context().close();

		// Signing out deletes the row behind the token.
		await api(page.request, 'session.signOut');
		expect(await sql('select 1 from sessions where id = $1', [own.id])).toHaveLength(0);
	});

	test('a session from before the migration still works after it', async ({ browser, baseURL }) => {
		test.skip(ON_SQLITE, 'the migration is older than SQLite');
		const [user] = await sql('select id from users where email = $1', [SEED.member.email]);
		const token = newSessionToken();
		const file = readdirSync(MIGRATIONS).find((f) => f.startsWith('0013_'))!;
		const migration = readFileSync(`${MIGRATIONS}/${file}`, 'utf8');

		// The migration itself, on a table of its own that shadows `sessions`
		// for this connection, so the suite's other sessions stay as they are.
		const client = new pg.Client({
			connectionString:
				process.env.E2E_DATABASE_URL ?? 'postgres://acta:acta@localhost:5433/acta_tempus_e2e'
		});
		await client.connect();
		try {
			await client.query('create temp table sessions (like public.sessions including all)');
			await client.query('insert into sessions values ($1, $2, $3, $4)', [
				token,
				user.id,
				Date.now() + HOUR,
				Date.now()
			]);
			await client.query(migration);
			const { rows } = await client.query('select id from sessions');
			expect(rows).toEqual([{ id: sessionIdOf(token) }]);
			await client.query('insert into public.sessions select * from sessions');
		} finally {
			await client.end();
		}

		const page = await withCookie(browser, baseURL!, token);
		expect(await signedIn(page)).toBe(true);
		await page.context().close();
	});

	test('a new password ends the other sessions, not the current one', async ({ browser }) => {
		const { page, email } = await register(browser, 'Wechsel');
		const other = await secondDevice(browser, email, 'password123');
		await other.goto('/');
		await expect(other).not.toHaveURL(/\/login/);
		await settled(other);

		// A running timer belongs to the person, not to a session.
		const [person] = await sql('select id from users where email = $1', [email]);
		await api(page.request, 'projects.create', {
			title: 'Sitzung',
			status: 'active',
			budgetHours: 0,
			billable: true,
			description: ''
		});
		const { projects } = await frameData(page.request);
		await api(page.request, 'timer.start', { projectId: projects[0].id });
		const before = await sql('select * from active_timers where user_id = $1', [person.id]);
		expect(before).toHaveLength(1);

		// A wrong current password changes nothing.
		const wrong = await api(page.request, 'profile.changePassword', {
			currentPassword: 'falsch-falsch',
			newPassword: 'neues-passwort-1',
			confirmPassword: 'neues-passwort-1'
		});
		expect(wrong.status).not.toBe(200);
		expect(await signedIn(other)).toBe(true);

		// Through the form, so this page's own live stream sees the event too.
		await page.goto('/profile');
		await settled(page);
		await page.fill('input[name="currentPassword"]', 'password123');
		await page.fill('input[name="newPassword"]', 'neues-passwort-1');
		await page.fill('input[name="confirmPassword"]', 'neues-passwort-1');
		await page.getByRole('button', { name: 'Passwort ändern' }).click();
		await expect(page.getByText('Deine anderen Geräte sind abgemeldet.')).toBeVisible();

		// The other device's open page leaves by itself: its live stream ended.
		await expect(other).toHaveURL(/\/login/);
		expect(await signedIn(other)).toBe(false);
		await expect(page).toHaveURL(/\/profile/);
		expect(await signedIn(page)).toBe(true);
		expect(await sql('select id from sessions where user_id = $1', [person.id])).toEqual([
			{ id: sessionIdOf(await tokenOf(page)) }
		]);
		expect(await sql('select * from active_timers where user_id = $1', [person.id])).toEqual(
			before
		);
		await page.context().close();
		await other.context().close();
	});

	test('a password set by the org admin ends every session of the person', async ({
		page,
		browser
	}) => {
		await login(page);
		const email = `reset-${Date.now()}@example.com`;
		const created = await api(page.request, 'people.createMember', {
			email,
			username: email.split('@')[0],
			firstName: 'Rita',
			lastName: 'Reset',
			password: 'password123',
			role: 'member'
		});
		expect(created.status).toBe(200);
		const [person] = await sql('select id from users where email = $1', [email]);
		const member = await secondDevice(browser, email, 'password123');
		expect(await signedIn(member)).toBe(true);

		const reset = await api(page.request, 'people.resetPassword', {
			userId: person.id,
			password: 'neues-passwort-2'
		});
		expect(reset.status).toBe(200);
		expect(await signedIn(member)).toBe(false);
		expect(await signedIn(page)).toBe(true);
		await member.context().close();
	});
});
