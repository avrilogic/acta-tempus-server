import { expect, test, type Locator, type Page } from '@playwright/test';
import { SEED, api, freshPage, login, settled, setPlatform } from './helpers';
import { sql } from './db';

/**
 * Editing projects, customers and activities in their dialogs. The forms post
 * their draft as JSON: Selects and the id have no form field of their own, and
 * without them "Speichern" closed the dialog and saved nothing.
 */

const RUN = Date.now().toString(36);

async function save(page: Page, path: string, input: Record<string, unknown>) {
	expect((await api(page.request, path, input)).status).toBe(200);
}

/** Clicks until `shows` is visible: a click before hydration goes nowhere. */
async function openBy(click: () => Promise<unknown>, shows: Locator) {
	await expect(async () => {
		if (!(await shows.isVisible())) await click();
		await expect(shows).toBeVisible({ timeout: 1000 });
	}).toPass({ timeout: 15_000 });
}

async function pick(page: Page, label: string, option: string) {
	await page.locator('.app-dialog').getByRole('combobox', { name: label, exact: true }).click();
	await page.getByRole('option', { name: option, exact: true }).click();
}

test.describe('Master data dialogs', () => {
	test('a project’s customer, status and title change in the dialog', async ({ page }) => {
		await login(page);
		const title = `Kundenwechsel ${RUN}`;
		await save(page, 'projects.create', { title, customerId: 'c-mustertal' });
		const [{ id: projectId }] = await sql('select id from projects where title = $1', [title]);

		await page.goto('/projects');
		await settled(page);
		const edit = page.getByRole('menuitem', { name: 'Bearbeiten' });
		await openBy(
			() =>
				page
					.locator('.projTable__row')
					.filter({ hasText: title })
					.getByRole('button', { name: 'Aktionen' })
					.click(),
			edit
		);
		await edit.click();
		const dialog = page.locator('.app-dialog');
		await expect(dialog).toBeVisible();
		await pick(page, 'Kunde', 'Dekorwerk Nord AG');
		await pick(page, 'Status', 'Pausiert');
		await dialog.getByLabel('Titel *').fill(`${title} neu`);
		await dialog.getByRole('button', { name: 'Speichern' }).click();
		await expect(dialog).toBeHidden();

		const [saved] = await sql('select title, customer_id, status from projects where id = $1', [
			projectId
		]);
		expect(saved).toEqual({
			title: `${title} neu`,
			customer_id: 'c-dekorwerk',
			status: 'paused'
		});
		await expect(page.locator('.projTable__row').filter({ hasText: `${title} neu` })).toContainText(
			'Pausiert'
		);

		// Back to internal: the empty choice clears the customer.
		await openBy(
			() =>
				page
					.locator('.projTable__row')
					.filter({ hasText: `${title} neu` })
					.getByRole('button', { name: 'Aktionen' })
					.click(),
			edit
		);
		await edit.click();
		await pick(page, 'Kunde', '— Intern —');
		await dialog.getByRole('button', { name: 'Speichern' }).click();
		await expect(dialog).toBeHidden();
		const [internal] = await sql('select customer_id from projects where id = $1', [projectId]);
		expect(internal.customer_id).toBeNull();

		await sql('delete from projects where id = $1', [projectId]);
	});

	test('a customer and an activity are renamed in their dialogs', async ({ page }) => {
		await login(page);
		await save(page, 'customers.create', { name: `Kunde ${RUN}` });
		const [{ id: customerId }] = await sql('select id from customers where name = $1', [
			`Kunde ${RUN}`
		]);
		await page.goto('/customers');
		await settled(page);
		const dialog = page.locator('.app-dialog');
		await openBy(
			() =>
				page
					.locator('.card')
					.filter({ hasText: `Kunde ${RUN}` })
					.getByTitle('Bearbeiten')
					.click(),
			dialog
		);
		await dialog.getByLabel('Name').first().fill(`Kunde ${RUN} neu`);
		await dialog.getByRole('button', { name: 'Speichern' }).click();
		await expect(dialog).toBeHidden();
		const [customer] = await sql('select name from customers where id = $1', [customerId]);
		expect(customer.name).toBe(`Kunde ${RUN} neu`);

		await save(page, 'activities.create', { name: `Tätigkeit ${RUN}` });
		const [{ id: activityId }] = await sql('select id from activities where name = $1', [
			`Tätigkeit ${RUN}`
		]);
		await page.goto('/settings/activities');
		await settled(page);
		await openBy(
			() =>
				page
					.locator('.activity-card')
					.filter({ hasText: `Tätigkeit ${RUN}` })
					.getByTitle('Bearbeiten')
					.click(),
			dialog
		);
		await dialog.locator('#act-name').fill(`Tätigkeit ${RUN} neu`);
		await dialog.getByRole('button', { name: 'Speichern' }).click();
		await expect(dialog).toBeHidden();
		const [activity] = await sql('select name from activities where id = $1', [activityId]);
		expect(activity.name).toBe(`Tätigkeit ${RUN} neu`);

		await sql('delete from activities where id = $1', [activityId]);
		await sql('delete from customers where id = $1', [customerId]);
	});
});

/** One MCP tool call as a stateless 2025 client sends it (specs/013). */
async function tool(page: Page, key: string, name: string, args: Record<string, unknown>) {
	const res = await page.request.post('/mcp', {
		headers: {
			'content-type': 'application/json',
			accept: 'application/json, text/event-stream',
			'mcp-protocol-version': '2025-06-18',
			authorization: `Bearer ${key}`
		},
		data: { jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name, arguments: args } }
	});
	const text = await res.text();
	const body = text.startsWith('{')
		? JSON.parse(text)
		: JSON.parse(
				text
					.split('\n')
					.find((l) => l.startsWith('data: '))!
					.slice(6)
			);
	return body.result.structuredContent;
}

test.describe('master data written by agents (specs/015)', () => {
	test('the app checks the organisation and logs its own changes (FR-023, FR-030)', async ({
		page
	}) => {
		await login(page);
		await sql(
			`insert into organizations (id, name, slug, created_at)
			 values ('org-e2e-md', 'Fremde Stammdaten', 'e2e-fremde-stammdaten', $1) on conflict (id) do nothing`,
			[Date.now()]
		);
		await sql(
			`insert into customers (id, org_id, name, short_name, city, color, initials)
			 values ('c-e2e-foreign', 'org-e2e-md', 'Fremdkunde', 'FK', '', '#000000', 'FK')
			 on conflict (id) do nothing`
		);
		const foreign = await api(page.request, 'projects.create', {
			title: `Fremd ${RUN}`,
			customerId: 'c-e2e-foreign',
			budgetHours: 0,
			billable: true
		});
		expect(foreign.status).toBe(400);
		expect(await sql('select id from projects where title = $1', [`Fremd ${RUN}`])).toHaveLength(0);
		const badColor = await api(page.request, 'customers.create', {
			name: `Farbe ${RUN}`,
			color: 'rot'
		});
		expect(badColor.status).toBe(400);

		await save(page, 'customers.create', { name: `Protokoll ${RUN}` });
		const [row] = await sql(
			`select c.id, c.short_name, c.agent_via, m.kind, m.via
			 from customers c join master_data_changes m on m.row_id = c.id and m.entity = 'customer'
			 where c.name = $1`,
			[`Protokoll ${RUN}`]
		);
		expect(row).toMatchObject({
			short_name: ('P' + RUN[0]).toUpperCase(),
			agent_via: null,
			kind: 'created',
			via: 'app'
		});
		await sql('delete from customers where id = $1', [row.id]);
	});

	test('marker, history, undo and the live list of a second person (US4)', async ({
		page,
		browser
	}) => {
		const admin = await freshPage(browser);
		await login(admin, SEED.superadmin);
		const settings = await setPlatform(admin.request, { mcpEnabled: true });
		expect(settings.status).toBe(200);
		await admin.close();
		await sql(`update organizations set agent_access = true where id = 'org-demo'`);

		await login(page, SEED.orgadmin);
		await sql(
			`update api_keys set revoked_at = $1 where user_id = 'u-nora' and revoked_at is null`,
			[Date.now()]
		);
		const created = await api(page.request, 'apiKeys.create', {
			name: `Pflege ${RUN}`,
			orgId: 'org-demo',
			scopes: ['masterdata'],
			writeWindowDays: 14,
			expiresInDays: 30
		});
		expect(created.status).toBe(200);
		const key = created.data.key as string;

		// A second person of the organisation has the projects open.
		const kai = await freshPage(browser);
		await login(kai, SEED.member);
		await kai.goto('/projects');
		await settled(kai);

		const title = `Agentenprojekt ${RUN}`;
		const made = await tool(page, key, 'create_project', {
			requestId: `m-${RUN}`,
			title,
			budgetHours: 50
		});
		expect(made.ok).toBe(true);
		await expect(kai.locator('.projTable__row').filter({ hasText: title })).toBeVisible({
			timeout: 15_000
		});
		await kai.close();
		const changed = await tool(page, key, 'update_project', {
			requestId: `u-${RUN}`,
			projectId: made.project.id,
			budgetHours: 70
		});
		expect(changed.ok).toBe(true);

		await page.goto('/projects');
		await settled(page);
		const row = page.locator('.projTable__row').filter({ hasText: title });
		await expect(row.getByTestId('agent-marker')).toBeVisible();
		const edit = page.getByRole('menuitem', { name: 'Bearbeiten' });
		await openBy(() => row.getByRole('button', { name: 'Aktionen' }).click(), edit);
		await edit.click();
		const dialog = page.locator('.app-dialog');
		const history = dialog.getByTestId('md-history');
		// An agent changed it: the history is open.
		await expect(history.getByTestId('md-history-row')).toHaveCount(2);
		await expect(history.getByTestId('md-history-row').first()).toContainText(
			'Budget: 50 h → 70 h'
		);
		await history.getByTestId('md-history-revert').first().click();
		await expect(dialog).toBeHidden();
		await expect
			.poll(
				async () =>
					(await sql('select budget_hours from projects where id = $1', [made.project.id]))[0]
						.budget_hours
			)
			.toBe(50);

		// A person's change takes the marker away (a save without one leaves it).
		await save(page, 'projects.update', {
			id: made.project.id,
			title,
			budgetHours: 60,
			status: 'active',
			billable: true
		});
		const [after] = await sql('select agent_via from projects where id = $1', [made.project.id]);
		expect(after.agent_via).toBeNull();

		expect((await api(page.request, 'projects.delete', { id: made.project.id })).status).toBe(200);
		await sql(`update organizations set agent_access = false where id = 'org-demo'`);
	});
});
