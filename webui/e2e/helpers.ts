import {
	expect,
	type APIRequestContext,
	type Browser,
	type Page,
	type Request
} from '@playwright/test';
import { api } from './rpc';

export { api };

/** Seed credentials (backend/crates/signup/src/demo.rs). */
export const SEED = {
	orgadmin: { email: 'nora@example.com', password: 'password123' },
	member: { email: 'kai@example.com', password: 'password123' },
	/** In the model "Werkstatt": records working time with the Stempeluhr (specs/012). */
	clock: { email: 'finn@example.com', password: 'password123' },
	superadmin: { email: 'superadmin@example.com', password: 'superadmin' }
};

/** The requests of a page that are on their way. The stream of the live events
 *  stays open for good and does not count; it is why Playwright's own
 *  `networkidle` never comes. */
const onTheWay = new WeakMap<Page, Set<Request>>();

function watch(page: Page) {
	const known = onTheWay.get(page);
	if (known) return known;
	const open = new Set<Request>();
	onTheWay.set(page, open);
	// A new document: nobody reports what the old one was still asking for. Moving
	// between pages inside the app is a "navigation" too, but asks for no document.
	let leaving = false;
	page.on('framenavigated', (frame) => {
		if (leaving && frame === page.mainFrame()) open.clear();
		leaving = false;
	});
	page.on('request', (r) => {
		if (r.isNavigationRequest() && r.frame() === page.mainFrame()) leaving = true;
		if (!r.url().endsWith('LiveService/Events')) open.add(r);
	});
	page.on('requestfinished', (r) => open.delete(r));
	page.on('requestfailed', (r) => open.delete(r));
	return open;
}

/** Waits until the page has had nothing to load for half a second. */
export async function settled(page: Page) {
	const open = watch(page);
	await page.waitForLoadState('load');
	const deadline = Date.now() + 15_000;
	for (let quiet = 0; quiet < 10; quiet = open.size ? 0 : quiet + 1) {
		if (Date.now() > deadline)
			throw new Error(`still loading: ${[...open].map((r) => r.url()).join(', ')}`);
		await page.waitForTimeout(50);
	}
}

/** Logs a seed user in and waits until the dashboard has loaded. */
export async function login(page: Page, user = SEED.orgadmin) {
	watch(page);
	// Leave the open page first: hooks renew the session cookie on every
	// request, and a live refresh landing after clearCookies() would log the
	// previous user in again (/login then redirects to the dashboard).
	await page.goto('about:blank');
	await page.context().clearCookies();
	await page.goto('/login');
	await page.fill('input[name="email"]', user.email);
	await page.fill('input[name="password"]', user.password);
	await page.click('button[type="submit"]');
	// A successful login redirects away from the login path.
	await expect(page).not.toHaveURL(/\/login/);
	// Seed org admins land in the organisation's onboarding; skip it for the tests.
	// Retry, because a click before hydration can go nowhere.
	if (page.url().includes('/onboarding')) {
		const skip = page.getByRole('button', { name: 'Später einrichten' });
		await expect(async () => {
			if (page.url().includes('/onboarding')) await skip.click();
			await expect(page).not.toHaveURL(/\/onboarding/, { timeout: 2000 });
		}).toPass({ timeout: 15_000 });
	}
	// Wait for hydration before working with interactive elements.
	await settled(page);
}

/** Opens the "save entry" dialog from the dashboard.
 *  Retry, because a click before Svelte hydration can go nowhere. */
export async function openNewEntryDialog(page: Page) {
	const button = page.getByRole('button', { name: 'Eintrag hinzufügen' });
	await expect(button).toBeVisible();
	await expect(async () => {
		await button.click();
		await expect(page.locator('.app-dialog')).toBeVisible({ timeout: 1000 });
	}).toPass({ timeout: 10_000 });
}

/** What the pages' frame knows: who is signed in, the organisation, its data, own entries. */
export async function frameData(request: APIRequestContext) {
	const DAY = 86_400_000;
	const ask = async (path: string, input?: Record<string, unknown>) => {
		const { status, data, error } = await api(request, path, input);
		if (status !== 200) throw new Error(`${path}: ${status} ${error?.message}`);
		return data;
	};
	const { me } = await ask('session.me');
	if (!me.currentUser.orgId) return me;
	const [master, { people }, { entries }] = await Promise.all([
		ask('masterData.list'),
		ask('people.listPeople'),
		ask('entries.list', { from: Date.now() - 21 * DAY, to: Date.now() + 21 * DAY })
	]);
	return { ...me, ...master, users: people, entries };
}

/** Sets the platform's settings: what `patch` does not name goes back to the default. */
export function setPlatform(request: APIRequestContext, patch: Record<string, unknown> = {}) {
	const settings = {
		registration: 'open',
		uploadsEnabled: true,
		uploadMaxMb: 10,
		orgQuotaMb: 1024,
		mcpEnabled: false,
		agentReportsEnabled: false,
		personReportsEnabled: false,
		orgSeats: 0,
		...patch
	};
	return api(request, 'admin.updateSettings', { settings });
}

/** Uploads a file to an entry or a project, as the documents endpoint expects it. */
export async function uploadDocument(
	request: APIRequestContext,
	origin: string,
	target: { entryId: string } | { projectId: string },
	file: { name: string; mimeType: string; buffer: Buffer }
) {
	const res = await request.post('/api/documents', {
		multipart: { ...target, file },
		// The server refuses posts from another site; the browser sends this header.
		headers: { origin }
	});
	const body = await res.text();
	return {
		status: res.status(),
		body,
		json: res.ok() ? (JSON.parse(body) as { id: string }) : null
	};
}

/** A page in a context of its own (another person), German like the suite. */
export async function freshPage(browser: Browser) {
	const context = await browser.newContext({ locale: 'de-DE' });
	return context.newPage();
}

/** A fresh solo account (own personal workspace), logged in on its own page. */
export async function register(browser: Browser, name: string) {
	const page = await freshPage(browser);
	const email = `${name.toLowerCase()}-${Date.now()}@example.com`;
	await page.goto('/login');
	const account = { firstName: name, lastName: 'Test', email, password: 'password123' };
	expect((await api(page.request, 'signUp.signUp', account)).status).toBe(200);
	// Straight into the app, past the setup wizard.
	await api(page.request, 'onboarding.skip');
	return { page, email };
}
