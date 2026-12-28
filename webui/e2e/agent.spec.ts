import { test, expect, type Page } from '@playwright/test';
import { SEED, api, freshPage, login, settled } from './helpers';
import { sql } from './db';

/**
 * The agent bridge in the browser (specs/013 US1, US2; quickstart Q17, Q18):
 * the platform switch, the organisation's agent access, the keys page and the
 * "Agent" marker on entries an agent described.
 */

test.describe.configure({ timeout: 120_000 });

/** Turns a shadcn switch to the wanted state. */
async function setSwitch(page: Page, testId: string, on: boolean) {
	const sw = page.getByTestId(testId);
	await expect(sw).toBeVisible();
	if ((await sw.getAttribute('aria-checked')) !== String(on)) await sw.click();
	await expect(sw).toHaveAttribute('aria-checked', String(on));
}

/** A raw stateless MCP call, as a 2025 client sends it. */
async function mcp(page: Page, key: string, name: string, args: Record<string, unknown>) {
	const res = await page.request.post('/mcp', {
		headers: {
			'content-type': 'application/json',
			accept: 'application/json, text/event-stream',
			'mcp-protocol-version': '2025-06-18',
			'user-agent': 'claude-code/2.1.0 (e2e)',
			authorization: `Bearer ${key}`
		},
		data: { jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name, arguments: args } }
	});
	expect(res.status()).toBe(200);
	const text = await res.text();
	const line = text.split('\n').find((l) => l.startsWith('data: '));
	return JSON.parse(line ? line.slice(6) : text).result.structuredContent;
}

test.describe('Agent bridge in the browser (specs/013)', () => {
	test.beforeAll(async () => {
		// A reused e2e database keeps kai's keys of earlier runs: at most 20 may be active.
		await sql(
			`update api_keys set revoked_at = $1 where user_id = 'u-kai' and revoked_at is null`,
			[Date.now()]
		);
	});

	test('admin switches the MCP service, the org admin agent access and its ceiling (Q17)', async ({
		browser
	}) => {
		const admin = await freshPage(browser);
		await login(admin, SEED.superadmin);
		await admin.goto('/admin/settings');
		await settled(admin);
		await setSwitch(admin, 'admin-mcp-enabled', true);
		await admin.getByRole('button', { name: 'Speichern' }).click();
		await expect(admin.getByText('Gespeichert').first()).toBeVisible();
		await admin.reload();
		await expect(admin.getByTestId('admin-mcp-enabled')).toHaveAttribute('aria-checked', 'true');

		const nora = await freshPage(browser);
		await sql(`update organizations set agent_access = false where id = 'org-demo'`);
		await login(nora, SEED.orgadmin);
		// The keys page says where the switch is and leads there.
		await nora.goto('/profile/api-keys');
		await settled(nora);
		await expect(nora.getByTestId('api-key-new')).toBeDisabled();
		await nora.getByRole('link', { name: 'In den Einstellungen einschalten' }).click();
		await expect(nora).toHaveURL(/\/settings#agent-access$/);
		await settled(nora);
		const card = nora.getByTestId('org-agent');
		await expect(card).toContainText('Agent-Zugriff');
		await expect(card).toContainText('Ausschalten trennt alle Agenten dieser Organisation sofort.');
		await setSwitch(nora, 'org-agent-access', true);
		await nora.getByTestId('org-agent-window').fill('21');
		await nora.getByTestId('org-agent-save').click();
		await expect(nora.getByText('Gespeichert').first()).toBeVisible();
		const [org] = await sql(
			`select agent_access, agent_write_window_max from organizations where id = 'org-demo'`
		);
		expect(org).toEqual({ agent_access: true, agent_write_window_max: 21 });
		await nora.reload();
		await expect(nora.getByTestId('org-agent-access')).toHaveAttribute('aria-checked', 'true');
		await expect(nora.getByTestId('org-agent-window')).toHaveValue('21');

		// A member cannot change it.
		const kai = await freshPage(browser);
		await login(kai, SEED.member);
		await sql(`update organizations set agent_access = false where id = 'org-demo'`);
		await kai.goto('/profile/api-keys');
		await settled(kai);
		await expect(kai.getByTestId('api-keys-none-allowed')).toContainText('ein Org-Admin');
		await expect(kai.getByTestId('api-keys-none-allowed').getByRole('link')).toHaveCount(0);
		const refused = await api(kai.request, 'organization.updateAgentAccess', {
			agentAccess: false,
			agentWriteWindowMax: 0
		});
		expect(refused.status).toBe(403);

		// Back to the default ceiling; access stays on for the next tests.
		await sql(
			`update organizations set agent_access = true, agent_write_window_max = 14 where id = 'org-demo'`
		);
		await Promise.all([admin.close(), nora.close(), kai.close()]);
	});

	test('keys page: create, shown once with setup lines, edit, revoke (Q16)', async ({ page }) => {
		// Names unique per run: a reused e2e database keeps the keys of earlier runs.
		const stamp = Date.now().toString(36);
		const name = `Claude Arbeitsrechner ${stamp}`;
		const renamedTo = `Claude Laptop ${stamp}`;
		await sql(`update organizations set agent_access = true where id = 'org-demo'`);
		await login(page, SEED.member);
		await page.goto('/profile');
		await page.getByTestId('tab-api-keys').click();
		await expect(page).toHaveURL(/\/profile\/api-keys$/);
		await settled(page);

		await page.getByTestId('api-keys-by-hand').locator('summary').click();
		await page.getByTestId('api-key-new').click();
		const dialog = page.getByTestId('api-key-dialog');
		await expect(dialog).toBeVisible();
		await expect(dialog).toContainText('Lesen');
		await expect(dialog).toContainText('Beschreiben');
		await expect(dialog).toContainText('Buchen');
		await expect(page.getByTestId('api-key-scope-describe')).toHaveAttribute(
			'aria-checked',
			'true'
		);
		await expect(page.getByTestId('api-key-scope-book')).toHaveAttribute('aria-checked', 'false');
		await expect(page.getByTestId('api-key-window')).toHaveValue('14');
		await expect(dialog).toContainText('höchstens 14 Tage');
		await expect(page.getByTestId('api-key-expiry')).toContainText('90 Tage');
		// Password managers stay out of the fields.
		await expect(page.getByTestId('api-key-name')).toHaveAttribute('data-1p-ignore', '');

		// The window is capped by the organisation.
		await page.getByTestId('api-key-name').fill(name);
		await page.getByTestId('api-key-window').fill('30');
		await expect(page.getByTestId('api-key-submit')).toBeDisabled();
		await page.getByTestId('api-key-window').fill('10');
		// No end is chosen in so many words.
		await page.getByTestId('api-key-expiry').click();
		await page.getByRole('option', { name: 'Unbegrenzt' }).click();
		await expect(dialog).toContainText('gilt, bis du ihn widerrufst');
		await page.getByTestId('api-key-submit').click();

		const created = page.getByTestId('api-key-created');
		await expect(created).toBeVisible();
		await expect(created).toContainText('Wird nur jetzt angezeigt');
		const key = await page.getByTestId('api-key-value').inputValue();
		expect(key).toMatch(/^atk_[0-9a-f]{16}_[A-Za-z0-9_-]{43}$/);
		const origin = new URL(page.url()).origin;
		await expect(created).toContainText(`${origin}/mcp`);
		await expect(created).toContainText('Bearer ${ACTA_TEMPUS_KEY}');
		await expect(created).toContainText('claude mcp add --transport http acta-tempus');
		// Each part has its button; the command is ready to run, with the key in it.
		const copied = () => page.evaluate(() => navigator.clipboard.readText());
		await page.context().grantPermissions(['clipboard-read', 'clipboard-write']);
		await page.getByTestId('api-key-copy').click();
		await expect(page.getByText('Kopiert.').first()).toBeVisible();
		await expect.poll(copied).toBe(key);
		await created.getByTestId('api-key-copy-command').click();
		await expect
			.poll(copied)
			.toBe(
				`claude mcp add --transport http acta-tempus ${origin}/mcp --header "Authorization: Bearer ${key}"`
			);
		await created.getByTestId('api-key-copy-json').click();
		await expect
			.poll(async () => JSON.parse(await copied()).mcpServers['acta-tempus'].headers)
			.toEqual({ Authorization: 'Bearer ${ACTA_TEMPUS_KEY}' });
		await page.getByTestId('api-key-done').click();

		const row = page.getByTestId('api-key').filter({ hasText: name });
		await expect(row).toContainText('nie benutzt');
		await expect(row).toContainText('bis 10 Tage zurück');
		await expect(row.getByTestId('api-key-end')).toHaveText('unbegrenzt gültig');
		await expect(row).toContainText(key.slice(0, 20));
		await expect(row.getByTestId('api-key-state')).toHaveText('aktiv');
		// The secret is not on the page any more.
		expect(await page.content()).not.toContain(key);

		// Used once: the list says so.
		await mcp(page, key, 'whoami', {});
		await page.reload();
		await settled(page);
		await expect(row).toContainText('zuletzt benutzt');
		await page.getByTestId('api-keys-by-hand').locator('summary').click();

		// Edit name and window (retry: a click before hydration goes nowhere).
		await expect(async () => {
			await row.getByTestId('api-key-edit').click();
			await expect(page.getByTestId('api-key-dialog')).toBeVisible({ timeout: 1000 });
		}).toPass({ timeout: 10_000 });
		await page.getByTestId('api-key-name').fill(renamedTo);
		await page.getByTestId('api-key-window').fill('7');
		await page.getByTestId('api-key-submit').click();
		const renamed = page.getByTestId('api-key').filter({ hasText: renamedTo });
		await expect(renamed).toContainText('bis 7 Tage zurück');

		// Revoke with confirmation: the key stops at once.
		await renamed.getByTestId('api-key-revoke').click();
		const confirm = page.getByRole('alertdialog');
		await expect(confirm).toContainText(renamedTo);
		await confirm.getByRole('button', { name: 'Widerrufen' }).click();
		await expect(renamed.getByTestId('api-key-state')).toHaveText('widerrufen');
		const after = await page.request.post('/mcp', {
			headers: { 'content-type': 'application/json', authorization: `Bearer ${key}` },
			data: { jsonrpc: '2.0', id: 1, method: 'tools/list', params: {} }
		});
		expect(after.status()).toBe(401);
	});

	test('the marker shows where an agent described an entry, live (Q18)', async ({ page }) => {
		await sql(`update organizations set agent_access = true where id = 'org-demo'`);
		await login(page, SEED.member);
		const created = await api(page.request, 'apiKeys.create', {
			name: 'Marker',
			orgId: 'org-demo',
			scopes: ['describe'],
			writeWindowDays: 14,
			expiresInDays: 30
		});
		const key = created.data.key as string;
		const text = `Vom Agenten beschrieben ${Date.now().toString(36)}`;
		const start = new Date().setHours(0, 30, 0, 0);
		const entry = await api(page.request, 'entries.create', {
			projectId: 'p-7211',
			startedAt: start,
			durationSec: 15 * 60,
			description: ''
		});
		const id = entry.data.id as string;

		// The dashboard is open while the agent writes: it updates without reload.
		await page.goto('/');
		await settled(page);
		const result = await mcp(page, key, 'describe_entries', {
			requestId: `marker-${Date.now()}`,
			items: [{ id, version: 1, description: text }]
		});
		expect(result.results[0]).toMatchObject({ ok: true });
		const row = page.getByTestId('dashboard-entry').filter({ hasText: text });
		await expect(row).toBeVisible({ timeout: 15_000 });
		const marker = row.getByTestId('agent-marker');
		await expect(marker).toHaveText('Agent');
		await expect(marker).toHaveAttribute('title', 'Vom Agenten geändert (claude-code)');

		// The entry dialog.
		await row.getByTitle('Bearbeiten').click();
		const dialog = page.locator('.app-dialog');
		await expect(dialog).toBeVisible();
		await expect(dialog.getByTestId('agent-marker')).toBeVisible();
		await page.keyboard.press('Escape');

		// The week grid, the calendar week and month.
		await page.goto('/time');
		await settled(page);
		const cell = page.locator(
			`[data-testid="week-cell"][data-key="p-7211:${new Date(new Date(start).setHours(0, 0, 0, 0)).toISOString().slice(0, 10)}"]`
		);
		await expect(async () => {
			await cell.click();
			await expect(page.getByTestId('week-entry').first()).toBeVisible({ timeout: 1000 });
		}).toPass({ timeout: 10_000 });
		await expect(
			page.getByTestId('week-entry').filter({ hasText: text }).getByTestId('agent-marker')
		).toBeVisible();
		const day = new Date(start).toLocaleDateString('sv-SE');
		await page.goto(`/calendar?view=week&date=${day}`);
		await expect(
			page.getByTestId('calendar-week').getByTestId('agent-marker').first()
		).toBeVisible();
		await page.goto(`/calendar?view=month&date=${day.slice(0, 8)}01`);
		await expect(
			page.getByTestId('calendar-month-day').getByTestId('agent-marker').first()
		).toBeVisible();

		// A change in the app makes the text the person's again.
		await api(page.request, 'entries.update', { id, description: 'Von Hand' });
		const [row2] = await sql(`select agent_via from time_entries where id = $1`, [id]);
		expect(row2.agent_via).toBeNull();
		await api(page.request, 'entries.delete', { id });
	});

	test('history in the entry dialog and the day undo in the calendar (Q11, T044)', async ({
		page
	}) => {
		await sql(`update organizations set agent_access = true where id = 'org-demo'`);
		await login(page, SEED.member);
		const created = await api(page.request, 'apiKeys.create', {
			name: 'Verlauf',
			orgId: 'org-demo',
			scopes: ['describe'],
			writeWindowDays: 14,
			expiresInDays: 30
		});
		const key = created.data.key as string;
		const stamp = Date.now().toString(36);
		const mine = `Von Hand ${stamp}`;
		const agents = `Agent ${stamp}`;
		const start = new Date().setHours(1, 0, 0, 0);
		const day = new Date(start).toLocaleDateString('sv-SE');
		const entry = await api(page.request, 'entries.create', {
			projectId: 'p-7211',
			startedAt: start,
			durationSec: 20 * 60,
			description: mine
		});
		const id = entry.data.id as string;
		const describe = async (version: number, requestId: string) => {
			const r = await mcp(page, key, 'describe_entries', {
				requestId,
				replace: true,
				items: [{ id, version, description: agents }]
			});
			expect(r.results[0]).toMatchObject({ ok: true });
		};
		await describe(1, `hist-1-${stamp}`);

		// The dialog shows the history open (an agent changed the entry); restore.
		await page.goto('/');
		await settled(page);
		const row = page.getByTestId('dashboard-entry').filter({ hasText: agents });
		await row.getByTitle('Bearbeiten').click();
		const history = page.getByTestId('entry-history');
		await expect(history).toBeVisible();
		const first = history.getByTestId('entry-history-row').first();
		await expect(first).toContainText('Agent Verlauf');
		await expect(first).toContainText(`„${mine}“ → „${agents}“`);
		await first.getByTestId('entry-history-restore').click();
		await expect(page.getByText('Wiederhergestellt.')).toBeVisible();
		await expect(page.getByTestId('dashboard-entry').filter({ hasText: mine })).toBeVisible();
		expect((await sql(`select description from time_entries where id = $1`, [id]))[0]).toEqual({
			description: mine
		});

		// The entry menu offers "Verlauf…": the undo is listed, nothing to restore.
		const back = page.getByTestId('dashboard-entry').filter({ hasText: mine });
		await back.getByTestId('entry-menu-button').click();
		await page.getByTestId('entry-menu-history').click();
		const rows = page.getByTestId('entry-history').getByTestId('entry-history-row');
		await expect(rows).toHaveCount(3);
		await expect(rows.first()).toContainText('Zurückgenommen');
		await expect(page.getByTestId('entry-history-restore')).toHaveCount(0);
		await page.keyboard.press('Escape');

		// The month: the day menu takes back the agent's changes of the day.
		await describe(3, `hist-2-${stamp}`);
		await page.goto(`/calendar?view=month&date=${day.slice(0, 8)}01`);
		await settled(page);
		const cell = page.locator(`[data-testid="calendar-month-day"][data-date="${day}"]`);
		await expect(cell.getByTestId('agent-marker')).toBeVisible();
		await cell.click({ button: 'right' });
		await page.getByTestId('agent-revert-day').click();
		const confirm = page.getByRole('alertdialog');
		await expect(confirm).toContainText('Agent-Änderungen vom');
		await confirm.getByRole('button', { name: 'Rückgängig machen' }).click();
		await expect(page.getByText(/Agent-Änderungen zurückgenommen: [1-9]/)).toBeVisible();
		expect(
			(await sql(`select description, agent_via from time_entries where id = $1`, [id]))[0]
		).toEqual({
			description: mine,
			agent_via: null
		});

		await api(page.request, 'entries.delete', { id });
		await api(page.request, 'apiKeys.revoke', { id: created.data.id });
	});
});

test.afterAll(async () => {
	await sql(`update organizations set agent_access = false where id = 'org-demo'`);
});
