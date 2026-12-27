import { createHash, randomBytes } from 'node:crypto';
import { test, expect, type Page } from '@playwright/test';
import { SEED, freshPage, login, settled } from './helpers';
import { sql } from './db';

/** A program signs in through the browser instead of taking a copied key (specs/024). */

test.describe.configure({ timeout: 90_000 });

/** Nobody listens there: the address the browser is sent to is all that counts. */
const BACK = 'http://127.0.0.1:9/callback';

/** What a program does first: it looks up how to sign in and introduces itself. */
async function introduce(page: Page, name: string) {
	const server = await (await page.request.get('/.well-known/oauth-authorization-server')).json();
	const client = await page.request.post(server.registration_endpoint, {
		data: { client_name: name, redirect_uris: [BACK] }
	});
	expect(client.status()).toBe(201);
	const { client_id } = await client.json();
	const verifier = randomBytes(32).toString('base64url');
	const query = new URLSearchParams({
		response_type: 'code',
		client_id,
		redirect_uri: BACK,
		code_challenge: createHash('sha256').update(verifier).digest('base64url'),
		code_challenge_method: 'S256',
		state: 'a&b=ü'
	});
	return { server, client_id, verifier, ask: `${server.authorization_endpoint}?${query}` };
}

/** Clicks and catches where the browser is sent. It has to arrive there, or the
 * next page is interrupted by it. */
async function sentTo(page: Page, testId: string): Promise<URL> {
	const there = (url: URL) => url.href.startsWith(BACK);
	await page.route(there, (route) => route.fulfill({ body: 'ok' }));
	await page.getByTestId(testId).click();
	await page.waitForURL(there);
	return new URL(page.url());
}

test.beforeAll(async () => {
	await sql(
		`insert into platform_settings (key, value, updated_at) values ('mcpEnabled', 'true', 0)
		 on conflict (key) do update set value = 'true'`
	);
	await sql(`update organizations set agent_access = true where id = 'org-demo'`);
	await sql(`update api_keys set revoked_at = 1 where user_id = 'u-kai' and revoked_at is null`);
});

test('a visitor signs in, allows two devices and disconnects one', async ({ browser }) => {
	const page = await freshPage(browser);
	const program = await introduce(page, 'Testprogramm');

	// Without a session the way leads over the sign-in and back, with everything in it.
	await page.goto(program.ask);
	await expect(page).toHaveURL(/\/login\?/);
	await page.getByLabel('E-Mail').fill(SEED.member.email);
	await page.getByLabel('Passwort').fill(SEED.member.password);
	await page.getByRole('button', { name: 'Anmelden', exact: true }).click();
	await expect(page.getByTestId('allow-program')).toContainText('auf diesem Computer');
	await expect(page.getByTestId('allow-read')).toBeDisabled();
	await expect(page.getByTestId('allow-book')).toHaveAttribute('aria-checked', 'true');
	await expect(page.getByTestId('allow-clock')).toHaveAttribute('aria-checked', 'false');

	const no = await sentTo(page, 'allow-no');
	expect(no.searchParams.get('error')).toBe('access_denied');

	for (const device of ['Büro', 'Laptop']) {
		await page.goto(program.ask);
		await settled(page);
		await expect(page.getByTestId('allow-name')).toHaveValue('Testprogramm');
		await page.getByTestId('allow-name').fill(device);
		await page.getByTestId('allow-describe').click();
		const yes = await sentTo(page, 'allow-yes');
		expect(yes.searchParams.get('state')).toBe('a&b=ü');
		expect(yes.searchParams.get('iss')).toBe(program.server.issuer);
		const got = await page.request.post(program.server.token_endpoint, {
			form: {
				grant_type: 'authorization_code',
				code: yes.searchParams.get('code')!,
				client_id: program.client_id,
				redirect_uri: BACK,
				code_verifier: program.verifier
			}
		});
		expect(got.status()).toBe(200);
		expect((await got.json()).scope).toBe('read book');
	}

	await page.goto('/profile/api-keys');
	await settled(page);
	await expect(page.getByTestId('program-address')).toHaveText(/\/mcp$/);
	const programs = page.getByTestId('program');
	await expect(programs).toHaveCount(2);
	await programs.filter({ hasText: 'Büro' }).getByTestId('api-key-revoke').click();
	await page.getByRole('alertdialog').getByRole('button', { name: 'Trennen' }).click();
	await expect(programs).toHaveCount(1);
	await expect(programs).toContainText('Laptop');
	await page.context().close();
});

test('a request that is not whole leads nobody anywhere', async ({ browser }) => {
	const page = await freshPage(browser);
	await login(page, SEED.member);
	const program = await introduce(page, 'Testprogramm');
	await page.goto(program.ask.replace(encodeURIComponent(BACK), 'https%3A%2F%2Fevil.test%2F'));
	await expect(page.getByTestId('allow-problem')).toContainText('andere Adresse');
	await expect(page.getByTestId('allow-yes')).toHaveCount(0);
	await page.context().close();
});
