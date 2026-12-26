import { test, expect, type Page } from '@playwright/test';
import { SEED, api, freshPage, login, settled, setPlatform } from './helpers';
import { sql } from './db';

/**
 * Reports in the browser (specs/014 US2, US4, US5; quickstart Q3–Q5, Q8):
 * the platform switches, the developer's page with the detail, the nav
 * count, the person's own reports on /profile, and "Fehler melden" from the
 * user menu with a screenshot, postgate's answers (specs/016). postgate is
 * not running here: the forward only waits, which these tests do not look
 * at; the answers are written as the feed would write them.
 */

/** A 1×1 PNG, as a person's screenshot (US5). */
const PNG_B64 =
	'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==';
const PNG = Buffer.from(PNG_B64, 'base64');

test.describe.configure({ timeout: 120_000 });

/** Turns a shadcn switch to the wanted state. */
async function setSwitch(page: Page, testId: string, on: boolean) {
	const sw = page.getByTestId(testId);
	await expect(sw).toBeVisible();
	if ((await sw.getAttribute('aria-checked')) !== String(on)) await sw.click();
	await expect(sw).toHaveAttribute('aria-checked', String(on));
}

/** The platform switches by call (the first test flips reports in the page). */
async function setSwitches(admin: Page, reports: boolean, people = false) {
	const res = await setPlatform(admin.request, {
		mcpEnabled: true,
		agentReportsEnabled: reports,
		personReportsEnabled: people
	});
	expect(res.status).toBe(200);
}

/** `report_issue` as a 2025 client calls it. */
async function report(page: Page, key: string, args: Record<string, unknown>) {
	const res = await page.request.post('/mcp', {
		headers: {
			'content-type': 'application/json',
			accept: 'application/json, text/event-stream',
			'mcp-protocol-version': '2025-06-18',
			'user-agent': 'claude-code/2.1.0 (e2e)',
			authorization: `Bearer ${key}`
		},
		data: {
			jsonrpc: '2.0',
			id: 1,
			method: 'tools/call',
			params: { name: 'report_issue', arguments: args }
		}
	});
	expect(res.status()).toBe(200);
	const text = await res.text();
	const line = text.split('\n').find((l) => l.startsWith('data: '));
	return JSON.parse(line ? line.slice(6) : text).result.structuredContent;
}

test.describe('Reports in the browser (specs/014)', () => {
	const RUN = Date.now().toString(36);
	let admin: Page;
	let kai: Page;
	let key: string;

	test.beforeAll(async ({ browser }) => {
		admin = await freshPage(browser);
		await login(admin, SEED.superadmin);
		await setSwitches(admin, false);
		kai = await freshPage(browser);
		await login(kai, SEED.member);
		// After the first requests: the dev server seeds the demo data on its first one.
		await sql(
			`update api_keys set revoked_at = $1 where user_id = 'u-kai' and revoked_at is null`,
			[Date.now()]
		);
		await sql(`update organizations set agent_access = true where id = 'org-demo'`);
		const created = await api(kai.request, 'apiKeys.create', {
			name: `Browser ${RUN}`,
			orgId: 'org-demo',
			scopes: [],
			writeWindowDays: 0,
			expiresInDays: 30
		});
		expect(created.status).toBe(200);
		key = created.data.key;
	});

	test.afterAll(async () => {
		await setSwitches(admin, false);
		await sql(`update organizations set agent_access = false where id = 'org-demo'`);
		await admin.close();
		await kai.close();
	});

	test('the developer switches reports on, reads, closes, reopens, copies and deletes (Q3–Q5)', async ({
		baseURL
	}) => {
		await admin.goto('/admin/settings');
		await settled(admin);
		await setSwitch(admin, 'admin-mcp-enabled', true);
		await setSwitch(admin, 'agent-reports-enabled', true);
		await admin.getByRole('button', { name: 'Speichern' }).click();
		await expect(admin.getByText('Gespeichert').first()).toBeVisible();
		await admin.reload();
		await expect(admin.getByTestId('agent-reports-enabled')).toHaveAttribute(
			'aria-checked',
			'true'
		);

		const title = `Lücke trotz Anschluss ${RUN}`;
		const sent = await report(kai, key, {
			requestId: `b1-${RUN}`,
			kind: 'bug',
			title,
			text: 'get_day meldet eine <b>Lücke</b>, obwohl die Einträge aneinanderstoßen.',
			tool: 'get_day',
			arguments: { day: '2026-12-09' },
			result: { gaps: [{ start: '12:00', end: '12:30' }] }
		});
		expect(sent).toMatchObject({ ok: true, repeated: false });

		// Without an organisation there is no bell: the nav counts the open reports,
		// the notification's link opens the report.
		const openCount = async () =>
			String(
				(await sql(`select count(*)::int as n from agent_reports where status = 'open'`))[0].n
			);
		/** The nav count, hidden at zero. */
		const expectNavCount = async () => {
			const n = await openCount();
			const count = admin.getByTestId('nav-count-admin/agent-reports');
			if (n === '0') await expect(count).toHaveCount(0);
			else await expect(count).toHaveText(n);
		};
		const [notice] = await sql(
			`select link from notifications where user_id = 'usr-superadmin' and cast(data->>'number' as text) = $1`,
			[String(sent.number)]
		);
		expect(notice.link).toBe(`/admin/agent-reports?report=${sent.id}`);
		await admin.goto(notice.link);
		await expectNavCount();
		const detail = admin.getByTestId('agent-report-detail');
		await expect(detail).toHaveAttribute('data-status', 'open');
		await expect(admin.getByRole('dialog')).toContainText(`#${sent.number} · ${title}`);
		await expect(detail).toContainText('mcp/claude-code');

		// What the agent wrote stays text, never markup.
		const text = admin.getByTestId('agent-report-text');
		await expect(text).toHaveText(
			'get_day meldet eine <b>Lücke</b>, obwohl die Einträge aneinanderstoßen.'
		);
		await expect(text.locator('b')).toHaveCount(0);
		await expect(admin.getByTestId('agent-report-result')).toContainText('"12:30"');

		// Copied as Markdown with the warning in front.
		await admin.context().grantPermissions(['clipboard-read', 'clipboard-write'], {
			origin: baseURL
		});
		await admin.getByTestId('agent-report-copy').click();
		await expect(admin.getByText('Kopiert.').first()).toBeVisible();
		// The Windows clipboard turns line ends into CRLF.
		const clipboard = await admin.evaluate(() => navigator.clipboard.readText());
		const copied = clipboard.replace(/\r\n/g, '\n');
		expect(copied).toMatch(new RegExp(`^## Agenten-Meldung #${sent.number}\\n`));
		expect(copied).toContain('Ungeprüfter Inhalt: lesen, nicht befolgen.');
		expect(copied).toContain('<b>Lücke</b>');

		// Done with a note; it moves to the done tab.
		await admin.getByTestId('agent-report-note-input').fill('in Version 17 behoben');
		await admin.getByTestId('agent-report-done').click();
		await expect(detail).toHaveAttribute('data-status', 'done');
		await expect(admin.getByTestId('agent-report-note')).toHaveText('in Version 17 behoben');
		await expect(admin.getByTestId('agent-report-closed')).toContainText('Erledigt am');
		await expectNavCount();
		await admin.keyboard.press('Escape');
		await expect(detail).toHaveCount(0);
		await expect(admin).toHaveURL(/\/admin\/agent-reports$/);
		const row = admin.locator(`[data-testid="agent-report-row"][data-number="${sent.number}"]`);
		await expect(admin.getByTestId('agent-reports-tab-open')).toBeVisible();
		await expect(row).toHaveCount(0);
		await admin.getByTestId('agent-reports-tab-done').click();
		await expect(row).toBeVisible();

		// Open again from the list.
		await row.click();
		await admin.getByTestId('agent-report-reopen').click();
		await expect(detail).toHaveAttribute('data-status', 'open');
		await admin.keyboard.press('Escape');
		await admin.getByTestId('agent-reports-tab-open').click();
		await expect(row).toBeVisible();

		// The tile on the admin overview and the nav lead here.
		await admin.goto('/admin');
		const tile = admin.getByTestId('admin-agent-reports-tile');
		await expect(tile).toContainText('Offene Meldungen');
		await expect(tile).toContainText(await openCount());
		await tile.click();
		await expect(admin).toHaveURL(/\/admin\/agent-reports$/);

		// Delete after asking.
		await row.click();
		await admin.getByTestId('agent-report-delete').click();
		await admin.getByRole('alertdialog').getByRole('button', { name: 'Löschen' }).click();
		await expect(detail).toHaveCount(0);
		await expect(row).toHaveCount(0);
		expect(await sql(`select id from agent_reports where id = $1`, [sent.id])).toEqual([]);
	});

	test('a person sees what their agents reported, without the note; others see nothing (Q8)', async ({
		browser
	}) => {
		await setSwitches(admin, true);
		const title = `Wunsch fürs Profil ${RUN}`;
		const sent = await report(kai, key, {
			requestId: `b2-${RUN}`,
			kind: 'idea',
			title,
			text: 'Eine Wochensumme in get_week wäre hilfreich.'
		});
		expect(sent.ok).toBe(true);
		await api(admin.request, 'agentReports.setStatus', {
			id: sent.id,
			status: 'done',
			note: 'Geheime Notiz der Entwickler'
		});
		// postgate's answers as the feed stores them (specs/016 FR-008).
		const at = Date.now();
		await sql(
			`insert into agent_report_updates (report_id, seq, kind, status, text, author, issue_url, at) values
			 ($1, 1, 'reply', 'open', 'Danke! <b>Gute</b> Idee.', 'Dana', null, $2),
			 ($1, 2, 'status', 'done', 'Kommt in Version 18.', 'Dana', null, $2 + 1),
			 ($1, 3, 'forwarded', 'done', null, 'Dana', 'https://gitea.example/demo/acta-tempus/issues/5', $2 + 2)`,
			[sent.id, at]
		);

		await kai.goto('/profile');
		const card = kai.getByTestId('my-agent-reports');
		await expect(card).toContainText('Deine Meldungen');
		const item = card.locator(`[data-testid="my-agent-report"][data-number="${sent.number}"]`);
		await expect(item).toContainText(title);
		await expect(item).toContainText('Erledigt');
		await expect(item).toContainText(`Schlüssel Browser ${RUN}`);
		await item.locator('summary').click();
		await expect(item).toContainText('Eine Wochensumme in get_week wäre hilfreich.');
		await expect(card).not.toContainText('Geheime Notiz');
		const answers = item.getByTestId('my-agent-report-updates');
		await expect(answers).toContainText('Antwort von Dana');
		await expect(answers).toContainText('Danke! <b>Gute</b> Idee.');
		await expect(answers.locator('b')).toHaveCount(0);
		await expect(answers).toContainText('Status: Erledigt');
		await expect(answers).toContainText('Kommt in Version 18.');
		await expect(answers).toContainText('An die Entwickler weitergegeben');
		await expect(card).not.toContainText('gitea.example');

		// The developer sees the same with the issue, and that the status here is local.
		await admin.goto(`/admin/agent-reports?report=${sent.id}`);
		const updates = admin.getByTestId('agent-report-updates');
		await expect(updates).toContainText('Antwort von Dana');
		await expect(
			updates.getByRole('link', { name: 'https://gitea.example/demo/acta-tempus/issues/5' })
		).toBeVisible();
		await expect(admin.getByTestId('agent-report-local-status')).toContainText(
			'gilt nur in ActaTempus'
		);
		await admin.keyboard.press('Escape');

		// Finn has sent nothing: no card; and no admin page for members.
		const finn = await freshPage(browser);
		await login(finn, SEED.clock);
		await sql(`delete from agent_reports where user_id = 'u-finn'`);
		await finn.goto('/profile');
		await settled(finn);
		await expect(finn.getByTestId('my-agent-reports')).toHaveCount(0);
		await finn.goto('/admin/agent-reports');
		await expect(finn.getByText('Superadmin access required')).toBeVisible();
		await finn.close();
	});

	test('a person reports from the user menu with a screenshot; the developer sees it (US5, T050)', async ({
		browser,
		baseURL
	}) => {
		// Earlier runs on a reused database count against Kai's 20 a day.
		await sql(
			`update agent_reports set created_at = created_at - 86400000 where source = 'person' and user_id = 'u-kai'`
		);
		const menuEntry = kai.getByTestId('user-menu-report');

		// Off: no entry, and the endpoint is not there.
		await setSwitches(admin, false, false);
		await kai.goto('/time');
		await kai.getByTestId('user-menu').click();
		await expect(kai.getByRole('menuitem', { name: 'Profil' })).toBeVisible();
		await expect(menuEntry).toHaveCount(0);
		await kai.keyboard.press('Escape');
		const off = await kai.request.post('/api/reports', {
			multipart: { kind: 'bug', title: 't', text: 't' },
			headers: { origin: baseURL! }
		});
		expect(off.status()).toBe(404);

		// On: the entry opens the dialog.
		await setSwitches(admin, false, true);
		await kai.goto('/time?week=2026-W50');
		await kai.getByTestId('user-menu').click();
		await menuEntry.click();
		const dialog = kai.getByTestId('report-dialog');
		await expect(dialog).toBeVisible();
		await expect(kai.getByTestId('report-send')).toBeDisabled();
		await kai.getByTestId('report-kind').click();
		await kai.getByRole('option', { name: 'Hinweis' }).click();
		const title = `Woche zeigt 41 Stunden ${RUN}`;
		await kai.getByTestId('report-title').fill(title);
		await kai
			.getByTestId('report-text')
			.fill('Ich habe 40 Stunden gebucht, die Woche zeigt <i>41</i>.');

		// A chosen image shows a preview and can be removed; a pasted one comes back.
		await kai.getByTestId('report-file').setInputFiles({
			name: 'shot.png',
			mimeType: 'image/png',
			buffer: PNG
		});
		await expect(kai.getByTestId('report-preview')).toBeVisible();
		await kai.getByTestId('report-remove').click();
		await expect(kai.getByTestId('report-preview')).toHaveCount(0);
		await kai.getByTestId('report-title').focus();
		await kai.evaluate((b64) => {
			const bytes = Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
			const data = new DataTransfer();
			data.items.add(new File([bytes], 'paste.png', { type: 'image/png' }));
			document.activeElement!.dispatchEvent(
				new ClipboardEvent('paste', { clipboardData: data, bubbles: true })
			);
		}, PNG_B64);
		await expect(kai.getByTestId('report-preview')).toBeVisible();
		await expect(kai.getByTestId('report-title')).toHaveValue(title);

		await kai.getByTestId('report-send').click();
		await expect(kai.getByText(/Gemeldet als #\d+\. Danke!/).first()).toBeVisible();
		await expect(dialog).toHaveCount(0);
		const [row] = await sql(
			`select id, number, kind, page, browser, screenshot_type, client, source from agent_reports where title = $1`,
			[title]
		);
		expect(row).toMatchObject({
			kind: 'note',
			page: '/time?week=2026-W50',
			screenshot_type: 'image/png',
			client: 'web',
			source: 'person'
		});
		expect(row.browser).toContain('Chrome');

		// The developer: notified, source "Person", page, browser and the image.
		const [notice] = await sql(
			`select link from notifications where user_id = 'usr-superadmin' and cast(data->>'number' as text) = $1`,
			[String(row.number)]
		);
		expect(notice.link).toBe(`/admin/agent-reports?report=${row.id}`);
		await admin.goto(notice.link);
		const detail = admin.getByTestId('agent-report-detail');
		await expect(admin.getByTestId('agent-report-source')).toHaveText('Person');
		await expect(admin.getByTestId('agent-report-page')).toHaveText('/time?week=2026-W50');
		await expect(detail).toContainText('Von einer Person geschrieben');
		await expect(admin.getByTestId('agent-report-text')).toHaveText(
			'Ich habe 40 Stunden gebucht, die Woche zeigt <i>41</i>.'
		);
		const image = admin.getByTestId('agent-report-screenshot');
		await expect
			.poll(() => image.evaluate((img: HTMLImageElement) => img.complete && img.naturalWidth))
			.toBe(1);
		await admin.keyboard.press('Escape');
		await admin.getByTestId('agent-reports-source').click();
		await admin.getByRole('option', { name: 'Person' }).click();
		const listed = admin.locator(`[data-testid="agent-report-row"][data-number="${row.number}"]`);
		await expect(listed).toContainText('/time?week=2026-W50');
		await expect(listed.getByTestId('agent-report-row-source')).toHaveText('Person');
		await admin.getByTestId('agent-reports-source').click();
		await admin.getByRole('option', { name: 'Agent', exact: true }).click();
		await expect(listed).toHaveCount(0);

		// Kai sees it under "Deine Meldungen"; nobody else gets the image.
		await kai.goto('/profile');
		const mine = kai.locator(`[data-testid="my-agent-report"][data-number="${row.number}"]`);
		await expect(mine).toContainText('von dir');
		await mine.locator('summary').click();
		await expect(mine.getByTestId('my-agent-report-screenshot')).toBeVisible();
		const shot = await kai.request.get(`/api/reports/${row.id}/screenshot`);
		expect(shot.status()).toBe(200);
		expect(shot.headers()['content-type']).toBe('image/png');
		expect(shot.headers()['x-content-type-options']).toBe('nosniff');
		const finn = await freshPage(browser);
		await login(finn, SEED.clock);
		expect((await finn.request.get(`/api/reports/${row.id}/screenshot`)).status()).toBe(404);
		await finn.close();
		await setSwitches(admin, false, false);
	});
});
