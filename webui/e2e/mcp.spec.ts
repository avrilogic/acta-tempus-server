import http from 'node:http';
import { test, expect, type APIRequestContext, type Page } from '@playwright/test';
import { Client, StreamableHTTPClientTransport } from '@modelcontextprotocol/client';
import { SEED, api, freshPage, login, register, setPlatform } from './helpers';
import { instant, sql } from './db';

/**
 * The MCP service at /mcp (specs/013 US1, US2; quickstart Q1–Q9): the gates
 * in front of the protocol, the read tools over both protocol eras, and the
 * describe tools with their rules. Keys are created through tRPC; the e2e
 * server runs with MCP_WRITES_PER_DAY=40.
 */

test.describe.configure({ timeout: 120_000 });

const MIN = 60_000;
const DAY = 24 * 60 * MIN;

type Json = Record<string, unknown> & { [key: string]: any }; // oxlint-disable-line typescript/no-explicit-any

async function setMcp(admin: Page, on: boolean, reports = false, people = false) {
	const res = await setPlatform(admin.request, {
		mcpEnabled: on,
		agentReportsEnabled: reports,
		personReportsEnabled: people
	});
	expect(res.status).toBe(200);
}

async function createKey(
	request: APIRequestContext,
	scopes: ('describe' | 'book' | 'masterdata')[] = ['describe'],
	name = 'E2E',
	orgId = 'org-demo',
	writeWindowDays: number | null = 14
) {
	const created = await api(request, 'apiKeys.create', {
		name,
		orgId,
		scopes,
		writeWindowDays,
		expiresInDays: 30
	});
	expect(created.status).toBe(200);
	return created.data as { id: string; key: string };
}

/** A raw JSON-RPC call as a 2025 client sends it (statelessly, no session). */
async function rpc(
	request: APIRequestContext,
	key: string | null,
	method: string,
	params: Json = {},
	headers: Record<string, string> = {}
) {
	const res = await request.post('/mcp', {
		headers: {
			'content-type': 'application/json',
			accept: 'application/json, text/event-stream',
			'mcp-protocol-version': '2025-06-18',
			...(key ? { authorization: `Bearer ${key}` } : {}),
			...headers
		},
		data: { jsonrpc: '2.0', id: 1, method, params },
		maxRedirects: 0
	});
	const text = await res.text();
	// The stateless 2025 answer is one SSE event that closes at once, or JSON.
	const data = text.startsWith('{')
		? JSON.parse(text)
		: JSON.parse(
				text
					.split('\n')
					.find((l) => l.startsWith('data: '))
					?.slice(6) ?? 'null'
			);
	return { status: res.status(), headers: res.headers(), text, data };
}

async function modern(baseURL: string, key: string, name = 'e2e-agent') {
	const client = new Client(
		{ name, version: '1.0.0' },
		{ versionNegotiation: { mode: { pin: '2026-07-28' } } }
	);
	await client.connect(
		new StreamableHTTPClientTransport(new URL('/mcp', baseURL), {
			requestInit: { headers: { authorization: `Bearer ${key}` } }
		})
	);
	return client;
}

async function call(client: Client, name: string, args: Json = {}) {
	const result = await client.callTool({ name, arguments: args });
	const content = result.content as { type: string; text?: string }[];
	return {
		...result,
		data: result.structuredContent as Json,
		text: content.map((c) => c.text ?? '').join('')
	};
}

test.describe('MCP service (specs/013)', () => {
	let admin: Page;
	let kai: Page;

	test.beforeAll(async ({ browser }) => {
		admin = await freshPage(browser);
		await login(admin, SEED.superadmin);
		await setMcp(admin, true);
		kai = await freshPage(browser);
		await login(kai, SEED.member);
		await sql(`update organizations set agent_access = true where id = 'org-demo'`);
		// Another organisation with a project: foreign data exists on a fresh database too.
		await sql(
			`insert into organizations (id, name, slug, created_at)
			 values ('org-e2e-other', 'Andere Firma', 'e2e-andere-firma', $1) on conflict (id) do nothing`,
			[Date.now()]
		);
		await sql(
			`insert into projects (id, org_id, title, status, budget_hours)
			 values ('p-e2e-other', 'org-e2e-other', 'Fremdprojekt', 'active', 10) on conflict (id) do nothing`
		);
		// A timer an aborted run left behind.
		await sql(`delete from active_timers where user_id = 'u-kai'`);
		// A reused e2e database keeps kai's keys of earlier runs: at most 20 may be active.
		await sql(
			`update api_keys set revoked_at = $1 where user_id = 'u-kai' and revoked_at is null`,
			[Date.now()]
		);
	});

	test.afterAll(async () => {
		await sql(`update organizations set agent_access = false where id = 'org-demo'`);
		await admin.close();
		await kai.close();
	});

	test('gates: switch, host, origin, method, size and key (Q1–Q3)', async () => {
		const { key, id } = await createKey(kai.request, ['describe'], 'Gates');

		// Off: /mcp does not exist.
		await setMcp(admin, false);
		expect((await rpc(kai.request, key, 'tools/list')).status).toBe(404);
		await setMcp(admin, true);
		expect((await rpc(kai.request, key, 'tools/list')).status).toBe(200);

		// Only the configured hosts; a browser page of another origin is refused.
		expect((await rpc(kai.request, key, 'tools/list', {}, { host: 'evil.example' })).status).toBe(
			404
		);
		expect(
			(await rpc(kai.request, key, 'tools/list', {}, { origin: 'https://evil.example' })).status
		).toBe(403);

		// POST only, at most 256 KiB.
		const get = await kai.request.get('/mcp', {
			headers: { authorization: `Bearer ${key}` },
			maxRedirects: 0
		});
		expect(get.status()).toBe(405);
		expect(get.headers()['allow']).toBe('POST');
		const big = await kai.request.post('/mcp', {
			headers: { 'content-type': 'application/json', authorization: `Bearer ${key}` },
			data: JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'ping', pad: 'x'.repeat(300_000) })
		});
		expect(big.status()).toBe(413);

		// Every bad key is the same 401 with a Bearer challenge.
		const revoked = await createKey(kai.request, [], 'Widerrufen');
		await api(kai.request, 'apiKeys.revoke', { id: revoked.id });
		const expired = await createKey(kai.request, [], 'Abgelaufen');
		await sql(`update api_keys set expires_at = $2 where id = $1`, [expired.id, Date.now() - MIN]);
		const unknown = `atk_${'0'.repeat(16)}_${'A'.repeat(43)}`;
		const bodies = new Set<string>();
		for (const bad of [null, 'kein-schluessel', unknown, revoked.key, expired.key]) {
			const r = await rpc(kai.request, bad, 'tools/list');
			expect(r.status, String(bad)).toBe(401);
			expect(r.headers['www-authenticate']).toMatch(/^Bearer/);
			bodies.add(r.text);
		}
		expect(bodies.size).toBe(1);

		// A team organisation that switches agent access off stops the key at once.
		await sql(`update organizations set agent_access = false where id = 'org-demo'`);
		expect((await rpc(kai.request, key, 'tools/list')).status).toBe(401);
		await sql(`update organizations set agent_access = true where id = 'org-demo'`);

		// Used keys show when they were used.
		const list = await api(kai.request, 'apiKeys.list');
		expect(list.data.find((k: { id: string }) => k.id === id).lastUsedAt).toBeGreaterThan(0);
	});

	test('read tools over the 2025 and the 2026 protocol (Q4–Q6)', async ({ baseURL }) => {
		const read = await createKey(kai.request, [], 'Nur lesen');

		// 2025: initialize answers statelessly, without a session.
		const init = await rpc(kai.request, read.key, 'initialize', {
			protocolVersion: '2025-06-18',
			capabilities: {},
			clientInfo: { name: 'raw-2025', version: '1' }
		});
		expect(init.status).toBe(200);
		expect(init.headers['mcp-session-id']).toBeUndefined();
		expect(init.data.result.serverInfo.name).toBe('acta-tempus');
		expect(init.data.result.instructions).toContain('replace: true');
		const listed = await rpc(kai.request, read.key, 'tools/list');
		expect(listed.data.result.tools.map((t: { name: string }) => t.name)).toEqual([
			'get_day',
			'get_project',
			'list_activities',
			'list_changes',
			'list_customers',
			'list_entries',
			'list_projects',
			'whoami'
		]);
		const who2025 = await rpc(kai.request, read.key, 'tools/call', {
			name: 'whoami',
			arguments: {}
		});
		expect(who2025.data.result.structuredContent).toMatchObject({
			person: { name: 'Kai Sample' },
			organisation: { name: expect.any(String), kind: 'team' },
			rights: ['read'],
			writeWindow: { days: 0, from: null, to: null }
		});

		// 2026: the same over the per-request envelope.
		const client = await modern(baseURL!, read.key);
		const who = await call(client, 'whoami');
		expect(who.data).toMatchObject({
			rights: ['read'],
			timeZone: expect.any(String),
			today: expect.stringMatching(/^\d{4}-\d{2}-\d{2}$/),
			limits: { requestsPerMinute: 120, writesPerDay: 40, pageSize: 100 },
			key: { name: 'Nur lesen', prefix: read.key.slice(0, 20) }
		});

		// Projects: active and internal of the organisation, by customer and title.
		const projects = await call(client, 'list_projects');
		const expected = await sql(
			`select p.id from projects p left join customers c on c.id = p.customer_id
			 where p.org_id = 'org-demo' and p.status in ('active', 'internal')
			 order by c.name asc nulls first, p.title, p.id`
		);
		expect(projects.data.projects.map((p: { id: string }) => p.id)).toEqual(
			expected.map((p) => p.id)
		);
		expect(projects.data.activities.length).toBeGreaterThan(0);
		const all = await call(client, 'list_projects', { includeInactive: true });
		expect(all.data.projects.length).toBeGreaterThanOrEqual(projects.data.projects.length);

		// A day: entries by start, gaps of at least a minute, worked time of the day.
		const day = who.data.today as string;
		const base = new Date(`${day}T00:00:00`).getTime() - 2 * DAY;
		const dayKey = new Date(base).toLocaleDateString('sv-SE');
		const made: string[] = [];
		for (const [h, m, minutes, text] of [
			[5, 0, 60, 'Früh A'],
			[6, 30, 30, 'Früh B']
		] as const) {
			const r = await api(kai.request, 'entries.create', {
				projectId: 'p-7211',
				startedAt: base + h * 60 * MIN + m * MIN,
				durationSec: minutes * 60,
				description: text
			});
			made.push(r.data.id);
		}
		const got = await call(client, 'get_day', { day: dayKey });
		const entries = got.data.entries as Json[];
		expect(entries.map((e) => e.start)).toEqual(entries.map((e) => e.start).sort());
		const early = entries.filter((e) => made.includes(e.id));
		expect(early.map((e) => e.description)).toEqual(['Früh A', 'Früh B']);
		expect(early[0]).toMatchObject({
			day: dayKey,
			durationSec: 3600,
			duration: '01:00',
			projectId: 'p-7211',
			version: 1,
			agent: null,
			writable: false
		});
		expect(early[0].start).toMatch(/T05:00:00[+-]\d{2}:\d{2}$/);
		expect(got.data.gaps).toContainEqual(
			expect.objectContaining({ durationSec: 30 * 60, start: early[0].end, end: early[1].start })
		);
		// Worked time = the union of the day's entries (kai records from entries).
		const blocks = entries
			.map((e) => [Date.parse(e.start), Date.parse(e.end)])
			.sort((a, b) => a[0] - b[0]);
		let worked = 0;
		let reach = -Infinity;
		for (const [s, e] of blocks) {
			worked += Math.max(0, e - Math.max(s, reach));
			reach = Math.max(reach, e);
		}
		expect(got.data.worked).toEqual({ seconds: Math.round(worked / 1000), mode: 'entries' });
		expect(got.data.writable).toBe(false);

		// The timer: details here, none from another organisation.
		const t = await api(kai.request, 'timer.start', {
			projectId: 'p-7211',
			description: 'MCP-Timer',
			startedAt: Date.now() - 5 * MIN
		});
		expect(t.status).toBe(200);
		const today = await call(client, 'get_day');
		expect(today.data.timer).toMatchObject({
			running: true,
			here: true,
			version: t.data.timer.version,
			description: 'MCP-Timer',
			state: 'running'
		});
		const [other] = await sql(`select id from organizations where id <> 'org-demo' limit 1`);
		await sql(`update active_timers set org_id = $1 where user_id = 'u-kai'`, [other.id]);
		expect((await call(client, 'get_day')).data.timer).toEqual({ running: true, here: false });
		await sql(`update active_timers set org_id = 'org-demo' where user_id = 'u-kai'`);
		const stop = await api(kai.request, 'timer.stop', {
			version: t.data.timer.version
		});
		for (const e of stop.data.entries) made.push(e.id);

		// Pages of at most 100 (fewer when the text grows past ~25,000 characters)
		// with a cursor; spans over 43 days are refused.
		const from = Date.UTC(2026, 0, 5, 8, 0);
		await sql(`delete from time_entries where id like 'e-page-%'`);
		await sql(
			`insert into time_entries (id, user_id, project_id, date, started_at, duration_sec, description, version)
			 with recursive n (n) as (select 0 union all select n + 1 from n where n < 104)
			 select 'e-page-' || n, 'u-kai', 'p-6510', ${instant('$1::bigint + n * 600000')},
			        $1::bigint + n * 600000, 300, 'Seite ' || n, 1
			 from n`,
			[from]
		);
		const seen: string[] = [];
		let cursor: string | null | undefined;
		let pages = 0;
		do {
			const page = await call(client, 'list_entries', {
				from: '2026-01-05',
				to: '2026-01-06',
				projectId: 'p-6510',
				...(cursor ? { cursor } : {})
			});
			expect(page.data.entries.length).toBeGreaterThan(0);
			expect(page.data.entries.length).toBeLessThanOrEqual(100);
			expect(page.text.length).toBeLessThan(26_000);
			seen.push(...page.data.entries.map((e: Json) => e.description));
			cursor = page.data.nextCursor;
			pages++;
		} while (cursor && pages < 10);
		expect(pages).toBeGreaterThan(1);
		expect(seen).toEqual(Array.from({ length: 105 }, (_, n) => `Seite ${n}`));
		await sql(`delete from time_entries where id like 'e-page-%'`);
		const tooLong = await call(client, 'list_entries', { from: '2026-01-01', to: '2026-02-13' });
		expect(tooLong.isError).toBe(true);
		expect(tooLong.data).toMatchObject({ ok: false, reason: 'invalid' });

		// The key keeps its organisation whatever the browser has active.
		await sql(`update users set org_id = null where id = 'u-kai'`);
		expect((await call(client, 'whoami')).data.organisation.kind).toBe('team');
		await sql(`update users set org_id = 'org-demo' where id = 'u-kai'`);

		await client.close();
		for (const id of made) await api(kai.request, 'entries.delete', { id });
	});

	test('describe: per-item results, a person’s text, version, window (Q7, Q8)', async ({
		baseURL
	}) => {
		const { key } = await createKey(kai.request, ['describe'], 'Beschreiben');
		const client = await modern(baseURL!, key, 'claude-code');
		expect((await client.listTools()).tools.map((t) => t.name)).toEqual([
			'describe_entries',
			'describe_timer',
			'get_day',
			'get_project',
			'list_activities',
			'list_changes',
			'list_customers',
			'list_entries',
			'list_projects',
			'revert_change',
			'split_entry',
			'whoami'
		]);

		const yesterday = Date.now() - DAY;
		const start = new Date(yesterday).setHours(4, 0, 0, 0);
		const made: string[] = [];
		for (const [i, text] of ['', '', 'Von Hand'].entries()) {
			const r = await api(kai.request, 'entries.create', {
				projectId: 'p-7211',
				startedAt: start + i * 30 * MIN,
				durationSec: 20 * 60,
				description: text
			});
			made.push(r.data.id);
		}
		const dayKey = new Date(start).toLocaleDateString('sv-SE');
		const before = await call(client, 'get_day', { day: dayKey });

		const batch = await call(client, 'describe_entries', {
			requestId: 'batch-1',
			items: [
				{ id: made[0], version: 1, description: 'Review MR !42' },
				{ id: made[1], version: 1, description: 'Standup', activityId: null },
				{ id: made[2], version: 1, description: 'Agententext' }
			]
		});
		const [r0, r1, r2] = batch.data.results as Json[];
		expect(r0).toMatchObject({
			id: made[0],
			ok: true,
			operationId: expect.stringMatching(/^op-/),
			entry: {
				description: 'Review MR !42',
				version: 2,
				agent: { via: 'mcp/claude-code', key: 'Beschreiben' }
			}
		});
		expect(r1.ok).toBe(true);
		expect(r1.operationId).not.toBe(r0.operationId);
		// A person's text stays unless the agent asks to replace it.
		expect(r2).toMatchObject({ id: made[2], ok: false, reason: 'human_text', text: 'Von Hand' });

		const replaced = await call(client, 'describe_entries', {
			requestId: 'replace-1',
			replace: true,
			items: [{ id: made[2], version: 1, description: 'Agententext' }]
		});
		expect(replaced.data.results[0]).toMatchObject({ ok: true, entry: { version: 2 } });
		const [history] = await sql(
			`select before->>'description' b, after->>'description' a, via, key_id from entry_changes
			 where entry_id = $1 and kind = 'updated'`,
			[made[2]]
		);
		expect(history).toMatchObject({ b: 'Von Hand', a: 'Agententext', via: 'mcp/claude-code' });

		// A stale version comes back with the current entry.
		const stale = await call(client, 'describe_entries', {
			requestId: 'stale-1',
			items: [{ id: made[0], version: 1, description: 'zu spät' }]
		});
		expect(stale.data.results[0]).toMatchObject({
			ok: false,
			reason: 'stale',
			current: { id: made[0], version: 2, description: 'Review MR !42' }
		});

		// Outside the window, transferred, too long, control characters, foreign activity.
		const old = await api(kai.request, 'entries.create', {
			projectId: 'p-7211',
			startedAt: Date.now() - 20 * DAY,
			durationSec: 600,
			description: ''
		});
		made.push(old.data.id);
		await sql(`update time_entries set transferred = true where id = $1`, [made[1]]);
		const [other] = await sql(`select id from organizations where id <> 'org-demo' limit 1`);
		await sql(`insert into activities (id, org_id, name) values ('act-e2e-foreign', $1, 'Fremd')`, [
			other.id
		]);
		const refused = await call(client, 'describe_entries', {
			requestId: 'rules-1',
			items: [
				{ id: old.data.id, version: 1, description: 'zu alt' },
				{ id: made[1], version: 2, description: 'übertragen' },
				{ id: made[0], version: 2, description: 'x'.repeat(2001) },
				{ id: made[0], version: 2, description: 'Glocke\u0007' },
				{ id: made[0], version: 2, activityId: 'act-e2e-foreign' },
				{ id: 'e-gibt-es-nicht', version: 1, description: 'x' }
			]
		});
		expect((refused.data.results as Json[]).map((r) => r.reason)).toEqual([
			'window',
			'transferred',
			'invalid',
			'invalid',
			'invalid',
			'not_found'
		]);
		await sql(`delete from activities where id = 'act-e2e-foreign'`);

		// Describing never changes the working time of the day.
		const after = await call(client, 'get_day', { day: dayKey });
		expect(after.data.worked).toEqual(before.data.worked);

		// The same requestId again: the first answer, no second write.
		const [{ n: rowsBefore }] = await sql(`select count(*)::int n from entry_changes`);
		const again = await call(client, 'describe_entries', {
			requestId: 'batch-1',
			items: [{ id: made[0], version: 2, description: 'anders' }]
		});
		expect(again.data).toEqual(batch.data);
		const [{ n: rowsAfter }] = await sql(`select count(*)::int n from entry_changes`);
		expect(rowsAfter).toBe(rowsBefore);

		await client.close();
		await sql(`update time_entries set transferred = false where id = $1`, [made[1]]);
		for (const id of made) await api(kai.request, 'entries.delete', { id });
	});

	test('describe_timer: here only, with the version; the booking carries the text (Q8)', async ({
		baseURL
	}) => {
		const { key } = await createKey(kai.request, ['describe'], 'Timer');
		const client = await modern(baseURL!, key);
		const none = await call(client, 'describe_timer', {
			requestId: 'timer-0',
			version: 1,
			description: 'nichts läuft'
		});
		expect(none.data).toMatchObject({ ok: false, reason: 'not_found' });

		const t = await api(kai.request, 'timer.start', {
			projectId: 'p-7211',
			startedAt: Date.now() - 10 * MIN
		});
		const described = await call(client, 'describe_timer', {
			requestId: 'timer-1',
			version: t.data.timer.version,
			description: 'Vom Agenten'
		});
		expect(described.data).toMatchObject({
			ok: true,
			timer: { here: true, description: 'Vom Agenten', version: t.data.timer.version + 1 }
		});
		const stale = await call(client, 'describe_timer', {
			requestId: 'timer-2',
			version: t.data.timer.version,
			description: 'veraltet'
		});
		expect(stale.data).toMatchObject({ ok: false, reason: 'stale', current: { here: true } });

		const stopped = await api(kai.request, 'timer.stop', {
			version: described.data.timer.version
		});
		expect(stopped.data.entries[0].description).toBe('Vom Agenten');
		for (const e of stopped.data.entries) {
			await api(kai.request, 'entries.delete', { id: e.id });
		}
		await client.close();
	});

	test('limits and rights: 40 writes a day in the test, no describe without the right (Q9)', async ({
		baseURL
	}) => {
		const read = await createKey(kai.request, [], 'Ohne Beschreiben');
		const reader = await modern(baseURL!, read.key);
		// The tool does not exist for this key.
		await expect(
			reader.callTool({
				name: 'describe_entries',
				arguments: { requestId: 'r', items: [{ id: 'x', version: 1, description: 'x' }] }
			})
		).rejects.toThrow(/not found/);
		await reader.close();

		const { key } = await createKey(kai.request, ['describe'], 'Limit');
		const client = await modern(baseURL!, key);
		for (let i = 0; i < 40; i++) {
			const r = await call(client, 'describe_entries', {
				requestId: `limit-${i}`,
				items: [{ id: 'e-gibt-es-nicht', version: 1, description: 'x' }]
			});
			expect(r.isError, `write ${i}`).toBeFalsy();
		}
		const over = await call(client, 'describe_entries', {
			requestId: 'limit-40',
			items: [{ id: 'e-gibt-es-nicht', version: 1, description: 'x' }]
		});
		expect(over.isError).toBe(true);
		expect(over.data).toMatchObject({ ok: false, reason: 'limit', limit: 40 });
		// A retry of an answered request still gets its answer.
		const replay = await call(client, 'describe_entries', {
			requestId: 'limit-3',
			items: [{ id: 'e-gibt-es-nicht', version: 1, description: 'x' }]
		});
		expect(replay.isError).toBeFalsy();
		expect((await call(client, 'whoami')).data.limits.writesLeftToday).toBe(0);
		await client.close();
	});

	/** An entry of kai through the app; returns its id. */
	async function appEntry(
		startedAt: number,
		minutes: number,
		description = '',
		projectId = 'p-7211'
	) {
		const r = await api(kai.request, 'entries.create', {
			projectId,
			startedAt,
			durationSec: minutes * 60,
			description
		});
		expect(r.status).toBe(200);
		return r.data.id as string;
	}

	/** Local wall-clock time as the agent may send it (the server runs in the runner's zone). */
	const local = (ms: number) => new Date(ms).toLocaleString('sv-SE').replace(' ', 'T').slice(0, 16);
	const dayOf = (ms: number) => new Date(ms).toLocaleDateString('sv-SE');

	test('split_entry: contiguous parts, the sum and the rules (Q10, T038)', async ({ baseURL }) => {
		const { key } = await createKey(kai.request, ['describe'], 'Split');
		const client = await modern(baseURL!, key, 'claude-code');
		const start = new Date(Date.now() - 2 * DAY).setHours(13, 0, 0, 0);
		const id = await appEntry(start, 240);
		const [doc] = await sql(
			`insert into documents (id, project_id, entry_id, org_id, user_id, filename, mime_type, size, created_at)
			 values ('doc-e2e-split', 'p-7211', $1, 'org-demo', 'u-kai', 'beleg.pdf', 'application/pdf', 1, $2)
			 returning id`,
			[id, Date.now()]
		);
		const before = await call(client, 'get_day', { day: dayOf(start) });

		const parts = (...minutes: number[]) => minutes.map((m) => ({ durationSec: m * 60 }));
		const refused = async (requestId: string, args: Json) =>
			(await call(client, 'split_entry', { requestId, id, ...args })).data;
		expect(await refused('s-sum', { version: 1, parts: parts(90, 90) })).toMatchObject({
			ok: false,
			reason: 'sum',
			id
		});
		expect(
			await refused('s-short', {
				version: 1,
				parts: [{ durationSec: 30 }, { durationSec: 14_370 }]
			})
		).toMatchObject({ ok: false, reason: 'invalid' });
		expect(
			await refused('s-many', {
				version: 1,
				parts: [...parts(...Array(12).fill(19)), { durationSec: 720 }]
			})
		).toMatchObject({ ok: false, reason: 'invalid' });
		expect(await refused('s-stale', { version: 7, parts: parts(90, 150) })).toMatchObject({
			ok: false,
			reason: 'stale',
			current: { id, version: 1 }
		});
		// Nothing changed by the refusals.
		expect((await sql(`select version from time_entries where id = $1`, [id]))[0].version).toBe(1);

		const split = await call(client, 'split_entry', {
			requestId: 's-ok',
			id,
			version: 1,
			parts: [
				{ durationSec: 90 * 60, description: 'Bugfix Export' },
				{ durationSec: 150 * 60, description: 'Konzept Schnittstelle' }
			]
		});
		expect(split.data).toMatchObject({ ok: true, operationId: expect.stringMatching(/^op-/) });
		const [first, second] = split.data.entries as Json[];
		expect(first).toMatchObject({
			id,
			version: 2,
			durationSec: 5400,
			description: 'Bugfix Export',
			projectId: 'p-7211',
			agent: { via: 'mcp/claude-code', key: 'Split' }
		});
		expect(second).toMatchObject({
			durationSec: 9000,
			description: 'Konzept Schnittstelle',
			projectId: 'p-7211',
			billable: first.billable,
			start: first.end
		});
		expect(Date.parse(first.start)).toBe(start);
		expect(Date.parse(second.end)).toBe(start + 240 * MIN);
		// One operation; the attachment stays on the first part.
		const kinds = await sql(`select kind from entry_changes where op_id = $1 order by seq`, [
			split.data.operationId
		]);
		expect(kinds.map((r) => r.kind)).toEqual(['updated', 'created']);
		expect((await sql(`select entry_id from documents where id = $1`, [doc.id]))[0].entry_id).toBe(
			id
		);
		// The working time of the day is the same (SC-003).
		const after = await call(client, 'get_day', { day: dayOf(start) });
		expect(after.data.worked).toEqual(before.data.worked);
		// A retry gets the first answer.
		expect(
			(
				await call(client, 'split_entry', {
					requestId: 's-ok',
					id,
					version: 2,
					parts: parts(60, 30)
				})
			).data
		).toEqual(split.data);

		// A person's text is replaced only with replace: true; outside the window never.
		const human = await appEntry(start - 3 * 60 * MIN, 60, 'Von Hand');
		const asked = await call(client, 'split_entry', {
			requestId: 's-human',
			id: human,
			version: 1,
			parts: [{ durationSec: 1800, description: 'Teil A' }, { durationSec: 1800 }]
		});
		expect(asked.data).toMatchObject({ ok: false, reason: 'human_text', text: 'Von Hand' });
		const kept = await call(client, 'split_entry', {
			requestId: 's-human-2',
			id: human,
			version: 1,
			parts: parts(20, 40)
		});
		expect(kept.data.entries.map((e: Json) => e.description)).toEqual(['Von Hand', 'Von Hand']);
		const old = await appEntry(Date.now() - 20 * DAY, 60);
		expect(
			(
				await call(client, 'split_entry', {
					requestId: 's-old',
					id: old,
					version: 1,
					parts: parts(30, 30)
				})
			).data
		).toMatchObject({ ok: false, reason: 'window' });

		await client.close();
		await sql(`delete from documents where id = 'doc-e2e-split'`);
		const leftovers = [id, second.id, old, ...kept.data.entries.map((e: Json) => e.id)];
		for (const e of leftovers) await api(kai.request, 'entries.delete', { id: e });
	});

	test('list_changes: every way of writing once, in order, page by page (Q13, T040)', async ({
		baseURL
	}) => {
		const { key } = await createKey(kai.request, ['describe'], 'Feed');
		const client = await modern(baseURL!, key, 'claude-code');
		const startAt = await call(client, 'list_changes');
		expect(startAt.data).toMatchObject({
			changes: [],
			days: [],
			more: false,
			nextCursor: expect.stringMatching(/^c\d+$/),
			hint: expect.stringContaining('list_entries')
		});
		const cursor = startAt.data.nextCursor as string;

		const base = new Date(Date.now() - 3 * DAY).setHours(5, 0, 0, 0);
		const a = await appEntry(base, 30);
		const b = await appEntry(base + 40 * MIN, 20, 'Feed B');
		await api(kai.request, 'entries.update', {
			id: b,
			startedAt: base + 40 * MIN + DAY
		});
		const c = await appEntry(base + 70 * MIN, 10, 'Feed C');
		await api(kai.request, 'entries.delete', { id: c });
		const t = await api(kai.request, 'timer.start', {
			projectId: 'p-7211',
			startedAt: Date.now() - 10 * MIN
		});
		const sw = await api(kai.request, 'timer.switch', {
			version: t.data.timer.version,
			projectId: 'p-6510'
		});
		const switched = sw.data.entries[0].id as string;
		const undo = await api(kai.request, 'timer.undoSwitch', {
			version: sw.data.timer.version
		});
		const stop = await api(kai.request, 'timer.stop', {
			version: undo.data.timer.version
		});
		const stopped = (stop.data.entries as Json[]).map((e) => e.id as string);
		expect(stopped.length).toBeGreaterThan(0);
		const described = await call(client, 'describe_entries', {
			requestId: 'feed-1',
			items: [{ id: a, version: 1, description: 'Feed A' }]
		});
		expect(described.data.results[0].ok).toBe(true);
		// Another organisation's and another person's changes stay out.
		const [other] = await sql(`select id from organizations where id <> 'org-demo' limit 1`);
		await sql(
			`insert into entry_changes (op_id, entry_id, user_id, org_id, kind, at, via) values
			 ('op-e2e-foreign', 'e-e2e-foreign', 'u-kai', $1, 'created', $2, 'app'),
			 ('op-e2e-nora', 'e-e2e-nora', 'u-nora', 'org-demo', 'created', $2, 'app')`,
			[other.id, Date.now()]
		);

		const feed = await call(client, 'list_changes', { cursor });
		const changes = feed.data.changes as Json[];
		expect(changes.map((ch) => [ch.entryId, ch.kind, ch.via])).toEqual([
			[a, 'created', 'app'],
			[b, 'created', 'app'],
			[b, 'updated', 'app'],
			[c, 'created', 'app'],
			[c, 'deleted', 'app'],
			[switched, 'created', 'timer'],
			[switched, 'deleted', 'timer'],
			...stopped.map((id) => [id, 'created', 'timer']),
			[a, 'updated', 'mcp/claude-code']
		]);
		// The moved entry names both days; the deleted one its day; the agent its key.
		expect(changes[2].days).toEqual([dayOf(base), dayOf(base + DAY)]);
		expect(changes[4].days).toEqual([dayOf(base)]);
		expect(changes.at(-1)).toMatchObject({
			key: 'Feed',
			at: expect.stringMatching(/[+-]\d{2}:\d{2}$/)
		});
		expect(feed.data.days).toEqual(
			[...new Set([dayOf(base), dayOf(base + DAY), dayOf(Date.now())])].sort()
		);
		expect(feed.data).toMatchObject({ more: false, nextCursor: changes.at(-1)!.position });
		// From the new position: nothing new.
		const again = await call(client, 'list_changes', { cursor: feed.data.nextCursor });
		expect(again.data).toMatchObject({
			changes: [],
			nextCursor: feed.data.nextCursor,
			more: false
		});

		// Pages of two never skip or repeat.
		const paged: string[] = [];
		let next = cursor;
		for (let i = 0; i < 20; i++) {
			const page = await call(client, 'list_changes', { cursor: next, limit: 2 });
			paged.push(...(page.data.changes as Json[]).map((ch) => ch.position as string));
			next = page.data.nextCursor;
			if (!page.data.more) break;
		}
		expect(paged).toEqual(changes.map((ch) => ch.position));
		expect((await call(client, 'list_changes', { cursor: 'x12' })).data).toMatchObject({
			reason: 'invalid'
		});

		await client.close();
		await sql(`delete from entry_changes where op_id in ('op-e2e-foreign', 'op-e2e-nora')`);
		for (const id of [a, b, ...stopped]) {
			await api(kai.request, 'entries.delete', { id });
		}
	});

	test('history and undo: one change, a whole day, and the agent itself (Q11, T042, T043)', async ({
		browser,
		baseURL
	}) => {
		const { key } = await createKey(kai.request, ['describe'], 'Undo');
		const client = await modern(baseURL!, key, 'claude-code');
		const second = await createKey(kai.request, ['describe'], 'Undo 2');
		const other = await modern(baseURL!, second.key, 'claude-code');
		const base = new Date(Date.now() - 4 * DAY).setHours(5, 0, 0, 0);
		const day = dayOf(base);
		// An aborted run may have left agent-changed entries that day: the day undo would name them.
		const left = await sql(
			`select id from time_entries t where user_id = 'u-kai' and started_at >= $1 and started_at < $2
			 and exists (select 1 from entry_changes c where c.entry_id = t.id and c.via like 'mcp/%')`,
			[base - 5 * 60 * MIN, base + 19 * 60 * MIN]
		);
		for (const { id } of left) await api(kai.request, 'entries.delete', { id });
		const e1 = await appEntry(base, 60);
		const e2 = await appEntry(base + 90 * MIN, 30, 'Von Hand');
		const e3 = await appEntry(base + 150 * MIN, 120);
		const e4 = await appEntry(base + 300 * MIN, 30);
		const describe = async (
			requestId: string,
			id: string,
			version: number,
			text: string,
			c = client
		) =>
			(
				await call(c, 'describe_entries', {
					requestId,
					replace: true,
					items: [{ id, version, description: text }]
				})
			).data.results[0] as Json;
		const d1 = await describe('u-1', e1, 1, 'Agent 1');
		const d2 = await describe('u-2', e2, 1, 'Agent 2');
		const sp = (
			await call(client, 'split_entry', {
				requestId: 'u-3',
				id: e3,
				version: 1,
				parts: [
					{ durationSec: 3600, description: 'Teil 1' },
					{ durationSec: 3600, description: 'Teil 2' }
				]
			})
		).data;
		const part = sp.entries[1].id as string;

		// History of the split entry: newest first, the key's name, revertible.
		const history = await api(kai.request, 'entries.history', { id: e3 });
		expect(history.status).toBe(200);
		expect(history.data.map((r: Json) => [r.kind, r.via])).toEqual([
			['updated', 'mcp/claude-code'],
			['created', 'app']
		]);
		expect(history.data[0]).toMatchObject({
			operationId: sp.operationId,
			keyName: 'Undo',
			revertible: true,
			before: { durationSec: 7200, description: '' },
			after: { durationSec: 3600, description: 'Teil 1' }
		});
		expect(history.data[1]).toMatchObject({ actorName: 'Kai Sample', revertible: false });

		// Restore the split in the app: the original is back, the part gone.
		const undone = await api(kai.request, 'entries.revert', {
			operationId: sp.operationId
		});
		expect(undone.status).toBe(200);
		expect(undone.data).toEqual({ ok: true, entries: [e3], removed: [part] });
		expect(
			await sql(`select duration_sec, description, agent_via from time_entries where id = $1`, [e3])
		).toEqual([{ duration_sec: 7200, description: '', agent_via: null }]);
		expect(await sql(`select id from time_entries where id = $1`, [part])).toHaveLength(0);
		expect(
			await sql(
				`select via, revert_of from entry_changes where entry_id = $1 order by seq desc limit 1`,
				[e3]
			)
		).toEqual([{ via: 'app', revert_of: sp.operationId }]);
		// Not twice.
		expect((await api(kai.request, 'entries.revert', { operationId: sp.operationId })).status).toBe(
			409
		);

		// Changed since by the person: refused, naming the entry.
		await api(kai.request, 'entries.update', { id: e1, billable: false });
		const refused = await api(kai.request, 'entries.revert', {
			operationId: d1.operationId
		});
		expect(refused.status).toBe(409);
		expect(refused.error?.message).toBe(`changed_since:${e1}`);

		// The agent: only this key's operations; changed since is refused.
		expect(
			(await call(other, 'revert_change', { requestId: 'f-1', operationId: d2.operationId })).data
		).toMatchObject({ ok: false, reason: 'not_found' });
		const own = await call(client, 'revert_change', {
			requestId: 'o-1',
			operationId: d2.operationId
		});
		expect(own.data).toMatchObject({
			ok: true,
			entries: [{ id: e2, description: 'Von Hand', agent: null }],
			removed: [],
			operationId: expect.stringMatching(/^op-/)
		});
		expect(
			(await call(client, 'revert_change', { requestId: 'o-2', operationId: d1.operationId })).data
		).toMatchObject({ ok: false, reason: 'changed_since', entries: [e1] });

		// An admin with entries:edit:any takes back a member's agent change.
		const d4 = await describe('u-4', e4, 1, 'Agent 4');
		const nora = await freshPage(browser);
		await login(nora, SEED.orgadmin);
		expect(
			(await api(nora.request, 'entries.revert', { operationId: d4.operationId })).status
		).toBe(200);
		await nora.close();

		// The whole day: the agent's remaining changes, newest first; changed ones named.
		await describe('u-5', e2, 3, 'Agent 5');
		const sp2 = (
			await call(client, 'split_entry', {
				requestId: 'u-6',
				id: e3,
				version: 3,
				parts: [
					{ durationSec: 1800, description: 'Neu 1' },
					{ durationSec: 5400, description: 'Neu 2' }
				]
			})
		).data;
		await describe('u-7', e3, 4, 'Neu 1 genauer');
		const dayUndo = await api(kai.request, 'entries.revertAgentDay', { day });
		expect(dayUndo.data).toEqual({
			reverted: 3,
			skipped: [{ entryId: e1, reason: 'changed_since' }]
		});
		expect(
			await sql(
				`select id, duration_sec, description, agent_via from time_entries where id = any($1) order by started_at`,
				[[e1, e2, e3, sp2.entries[1].id]]
			)
		).toEqual([
			// The person's change made the text theirs (R10).
			{ id: e1, duration_sec: 3600, description: 'Agent 1', agent_via: null },
			{ id: e2, duration_sec: 1800, description: 'Von Hand', agent_via: null },
			{ id: e3, duration_sec: 7200, description: '', agent_via: null }
		]);
		// Nothing left to take back on that day.
		expect((await api(kai.request, 'entries.revertAgentDay', { day })).data).toEqual({
			reverted: 0,
			skipped: [{ entryId: e1, reason: 'changed_since' }]
		});

		await client.close();
		await other.close();
		for (const id of [e1, e2, e3, e4]) await api(kai.request, 'entries.delete', { id });
	});

	test('booking: in a gap, never overlapping, inside the window, and undone (Q14, Q15, T049)', async ({
		baseURL
	}) => {
		const { key } = await createKey(kai.request, ['describe', 'book'], 'Buchen');
		const client = await modern(baseURL!, key, 'claude-code');
		const tools = (await client.listTools()).tools.map((t) => t.name);
		expect(tools).toHaveLength(17);
		expect(tools).toEqual(expect.arrayContaining(['create_entry', 'update_entry']));

		const dayMs = Date.now() - 5 * DAY;
		const at = (h: number, m = 0) => new Date(dayMs).setHours(h, m, 0, 0);
		// A free night on that day.
		const busy = await sql(
			`select id from time_entries where user_id = 'u-kai'
			 and started_at < $2 and started_at + duration_sec::bigint * 1000 > $1`,
			[at(0), at(5)]
		);
		for (const { id } of busy) await api(kai.request, 'entries.delete', { id });
		const existing = await appEntry(at(1), 30, 'Vorher');
		const worked = async () =>
			(await call(client, 'get_day', { day: dayOf(dayMs) })).data.worked.seconds as number;
		const workedBefore = await worked();

		const [project] = await sql(`select billable from projects where id = 'p-7211'`);
		const created = await call(client, 'create_entry', {
			requestId: 'b-1',
			projectId: 'p-7211',
			start: local(at(2)),
			end: local(at(3, 15)),
			description: 'Kundencall'
		});
		expect(created.data).toMatchObject({
			ok: true,
			operationId: expect.stringMatching(/^op-/),
			entry: {
				durationSec: 4500,
				description: 'Kundencall',
				billable: project.billable,
				agent: { via: 'mcp/claude-code', key: 'Buchen' }
			}
		});
		const id = created.data.entry.id as string;
		expect(await worked()).toBe(workedBefore + 4500);

		// A picture for the entry, with the key instead of a session.
		const attached = await kai.request.post(`/mcp/entries/${id}/documents`, {
			headers: { authorization: `Bearer ${key}` },
			multipart: { file: { name: 'bild.jpg', mimeType: 'image/jpeg', buffer: Buffer.from('jpg') } }
		});
		expect(attached.status()).toBe(200);
		const documents = await api(kai.request, 'documents.list', { entryId: id });
		expect(documents.data).toMatchObject([
			{ id: (await attached.json()).id, filename: 'bild.jpg', mimeType: 'image/jpeg' }
		]);

		const book = async (requestId: string, args: Json) =>
			(await call(client, 'create_entry', { requestId, projectId: 'p-7211', ...args })).data;
		// Overlapping an entry is refused naming it; touching is fine.
		expect(await book('b-2', { start: local(at(1, 15)), durationSec: 1800 })).toMatchObject({
			ok: false,
			reason: 'overlap',
			with: existing
		});
		const touching = await book('b-3', { start: local(at(1, 30)), end: local(at(2)) });
		expect(touching.ok).toBe(true);
		// The future, outside the window, a foreign project, both end and duration.
		expect(
			await book('b-4', { start: local(Date.now() + 10 * MIN), durationSec: 600 })
		).toMatchObject({
			reason: 'invalid'
		});
		expect(
			await book('b-5', {
				start: local(new Date(Date.now() - 20 * DAY).setHours(2, 0, 0, 0)),
				durationSec: 600
			})
		).toMatchObject({ reason: 'window' });
		const [foreign] = await sql(`select id from projects where org_id <> 'org-demo' limit 1`);
		expect(
			await book('b-6', { projectId: foreign.id, start: local(at(4)), durationSec: 600 })
		).toMatchObject({ reason: 'invalid' });
		expect(
			await book('b-7', { start: local(at(4)), end: local(at(4, 10)), durationSec: 600 })
		).toMatchObject({ reason: 'invalid' });

		// The running timer counts as taken.
		const t = await api(kai.request, 'timer.start', {
			projectId: 'p-7211',
			startedAt: Date.now() - 6 * MIN
		});
		// The seed may have an entry of kai right now: then that one is named first.
		const nowStart = Date.parse(local(Date.now() - 4 * MIN));
		const seedNow = await sql(
			`select id from time_entries where user_id = 'u-kai'
			 and started_at < $2 and started_at + duration_sec::bigint * 1000 > $1`,
			[nowStart, nowStart + 2 * MIN]
		);
		const hit = await book('b-8', { start: local(nowStart), durationSec: 120 });
		expect(hit).toMatchObject({ ok: false, reason: 'overlap' });
		expect(seedNow.length ? seedNow.map((r) => r.id) : ['timer']).toContain(hit.with);
		const stop = await api(kai.request, 'timer.stop', {
			version: t.data.timer.version
		});
		for (const e of stop.data.entries) await api(kai.request, 'entries.delete', { id: e.id });

		// Move and change the project; moving onto another entry is refused.
		const moved = await call(client, 'update_entry', {
			requestId: 'b-9',
			id,
			version: 1,
			start: local(at(3, 30)),
			projectId: 'p-6510'
		});
		expect(moved.data).toMatchObject({ ok: true, entry: { projectId: 'p-6510', version: 2 } });
		expect(Date.parse(moved.data.entry.start)).toBe(at(3, 30));
		expect(
			(
				await call(client, 'update_entry', {
					requestId: 'b-10',
					id,
					version: 2,
					start: local(at(1))
				})
			).data
		).toMatchObject({ ok: false, reason: 'overlap', with: existing });

		// Undo: first the move, then the booking itself.
		const back = await call(client, 'revert_change', {
			requestId: 'b-11',
			operationId: moved.data.operationId
		});
		expect(back.data).toMatchObject({ ok: true, entries: [{ id, projectId: 'p-7211' }] });
		const gone = await call(client, 'revert_change', {
			requestId: 'b-12',
			operationId: created.data.operationId
		});
		expect(gone.data).toMatchObject({ ok: true, entries: [], removed: [id] });
		expect(await sql(`select id from time_entries where id = $1`, [id])).toHaveLength(0);

		// Without "Buchen" the tools do not exist.
		const plain = await createKey(kai.request, ['describe'], 'Ohne Buchen');
		const describer = await modern(baseURL!, plain.key);
		await expect(
			describer.callTool({
				name: 'create_entry',
				arguments: { requestId: 'x', projectId: 'p-7211', start: local(at(4)), durationSec: 600 }
			})
		).rejects.toThrow(/not found/);
		await describer.close();
		await client.close();
		for (const e of [existing, touching.entry.id]) {
			await api(kai.request, 'entries.delete', { id: e });
		}
	});
});

// ── Reports from agents (specs/014) ─────────────────────────────────────────

/** A 1×1 PNG, as a person's screenshot (US5). */
const PNG = Buffer.from(
	'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==',
	'base64'
);

type FakeTicket = {
	id: string;
	number: number;
	requestId: string;
	externalId: string;
	body: Json;
	raw: string;
	status: 'STATUS_NEW' | 'STATUS_OPEN' | 'STATUS_DONE' | 'STATUS_DECLINED';
	repeats: number;
	appends: Json[];
	deleted: boolean;
};

type FakeUpdate = {
	seq: string;
	kind: string;
	ticketId: string;
	number: number;
	externalId: string;
	reporterRef: string;
	text?: string;
	status: string;
	issueUrl?: string;
	author?: string;
	createdAt: string;
};

const CONNECT_STATUS: Record<string, number> = {
	invalid_argument: 400,
	unauthenticated: 401,
	not_found: 404,
	already_exists: 409,
	resource_exhausted: 429,
	internal: 500,
	unavailable: 503
};

/** One message of a Connect stream: flag byte, length (big-endian), JSON. */
function connectFrame(value: unknown, flags = 0) {
	const data = Buffer.from(JSON.stringify(value));
	const head = Buffer.alloc(5);
	head[0] = flags;
	head.writeUInt32BE(data.length, 1);
	return Buffer.concat([head, data]);
}

/**
 * postgate's ReportService as far as ActaTempus uses it (specs/016
 * contracts/postgate.md), in the Connect protocol with JSON, on the port of
 * POSTGATE_URL in playwright.config.ts. Idempotent by request id like the
 * real one (the same id with other content is `already_exists`). `failing`
 * answers `unavailable` to everything; `loseSubmit` stores a ticket but
 * answers `internal`, as a timeout after the write would; `noStream` ends
 * every WatchUpdates at once, so only PullUpdates delivers; `echo` sends
 * each streamed update twice. The feed starts above any earlier run's
 * cursor, the e2e database keeps it.
 */
class FakePostgate {
	tickets: FakeTicket[] = [];
	updates: FakeUpdate[] = [];
	requests: { method: string; auth: string | undefined; contentType: string | undefined }[] = [];
	pulls: number[] = [];
	failing = false;
	loseSubmit = false;
	noStream = false;
	echo = false;
	private seq = Date.now();
	private streams = new Set<http.ServerResponse>();
	private server = http.createServer((req, res) => this.handle(req, res));

	start(port: number) {
		return new Promise<void>((done) => this.server.listen(port, done));
	}

	stop() {
		this.dropStreams();
		return new Promise<void>((done) => this.server.close(() => done()));
	}

	/** Ends the open streams, as a restart of postgate would. */
	dropStreams() {
		for (const res of this.streams) res.destroy();
		this.streams.clear();
	}

	ticket(externalId: string) {
		return this.tickets.find((t) => t.externalId === externalId && !t.deleted);
	}

	calls(method: string) {
		return this.requests.filter((r) => r.method === method).length;
	}

	private publish(t: FakeTicket, kind: string, extra: Partial<FakeUpdate> = {}) {
		const update: FakeUpdate = {
			seq: String(++this.seq),
			kind,
			ticketId: t.id,
			number: t.number,
			externalId: t.externalId,
			reporterRef: String((t.body.reporter as Json | undefined)?.ref ?? ''),
			status: t.status,
			createdAt: new Date().toISOString(),
			...extra
		};
		this.updates.push(update);
		for (const res of this.streams) {
			res.write(connectFrame({ update }));
			if (this.echo) res.write(connectFrame({ update }));
		}
		return update;
	}

	reply(t: FakeTicket, text: string, author = 'Dana') {
		return this.publish(t, 'UPDATE_KIND_REPLY', { text, author });
	}

	setStatus(t: FakeTicket, status: FakeTicket['status'], text?: string) {
		t.status = status;
		return this.publish(t, 'UPDATE_KIND_STATUS', { ...(text ? { text } : {}), author: 'Dana' });
	}

	forward(t: FakeTicket, issueUrl: string) {
		return this.publish(t, 'UPDATE_KIND_FORWARDED', { issueUrl, author: 'Dana' });
	}

	remove(t: FakeTicket) {
		t.deleted = true;
		return this.publish(t, 'UPDATE_KIND_DELETED');
	}

	private handle(req: http.IncomingMessage, res: http.ServerResponse) {
		const chunks: Buffer[] = [];
		req.on('data', (chunk: Buffer) => chunks.push(chunk));
		req.on('end', () => {
			const method = (req.url ?? '').replace('/postgate.v1.ReportService/', '');
			this.requests.push({
				method,
				auth: req.headers.authorization,
				contentType: req.headers['content-type']
			});
			const fail = (code: string, message = code) => {
				res.writeHead(CONNECT_STATUS[code] ?? 500, { 'content-type': 'application/json' });
				res.end(JSON.stringify({ code, message }));
			};
			if (this.failing) return fail('unavailable', 'down');
			if (req.headers.authorization !== 'Bearer pgk_e2e') return fail('unauthenticated');
			const raw = Buffer.concat(chunks);
			if (method === 'WatchUpdates') return this.watch(raw, res);
			if (req.headers['content-type'] !== 'application/json') return fail('invalid_argument');
			const body = JSON.parse(raw.toString('utf8') || '{}') as Json;
			const ok = (value: unknown) => {
				res.writeHead(200, { 'content-type': 'application/json' });
				res.end(JSON.stringify(value));
			};
			if (method === 'SubmitReport') {
				const same = this.tickets.find((t) => t.requestId === body.requestId);
				if (same) {
					return same.raw === JSON.stringify(body)
						? ok({ ticketId: same.id, number: same.number })
						: fail('already_exists', 'request_id was used for a different report');
				}
				const known = body.externalId && this.ticket(body.externalId);
				if (known) return ok({ ticketId: known.id, number: known.number, duplicate: true });
				if (!['KIND_BUG', 'KIND_IDEA', 'KIND_NOTE'].includes(body.kind))
					return fail('invalid_argument', 'kind');
				if (!['SOURCE_AGENT', 'SOURCE_PERSON'].includes(body.source))
					return fail('invalid_argument', 'source');
				if (!body.title || body.title.length > 200) return fail('invalid_argument', 'title');
				if (!body.text || body.text.length > 20_000) return fail('invalid_argument', 'text');
				const ticket: FakeTicket = {
					id: `00000000-0000-4000-8000-${String(this.tickets.length + 1).padStart(12, '0')}`,
					number: this.tickets.length + 1,
					requestId: body.requestId,
					externalId: body.externalId ?? '',
					body,
					raw: JSON.stringify(body),
					status: 'STATUS_NEW',
					repeats: 0,
					appends: [],
					deleted: false
				};
				this.tickets.push(ticket);
				if (this.loseSubmit) return fail('internal', 'lost');
				return ok({ ticketId: ticket.id, number: ticket.number });
			}
			if (method === 'AppendToReport') {
				const t = this.tickets.find(
					(x) =>
						!x.deleted &&
						(x.id === body.ticketId || (body.externalId && x.externalId === body.externalId))
				);
				if (!t) return fail('not_found', 'ticket not found');
				const same = t.appends.find((a) => a.requestId === body.requestId);
				if (same) {
					return JSON.stringify(same) === JSON.stringify(body)
						? ok({ ticketId: t.id, number: t.number, status: t.status })
						: fail('already_exists');
				}
				if (!body.text || body.text.length > 20_000) return fail('invalid_argument', 'text');
				t.appends.push(body);
				if (body.repeat) t.repeats++;
				if (t.status === 'STATUS_DONE' || t.status === 'STATUS_DECLINED') {
					t.status = 'STATUS_OPEN';
					this.publish(t, 'UPDATE_KIND_STATUS');
				}
				return ok({ ticketId: t.id, number: t.number, status: t.status });
			}
			if (method === 'PullUpdates') {
				const after = Number(body.after ?? 0);
				this.pulls.push(after);
				const list = this.updates.filter((u) => Number(u.seq) > after).slice(0, body.limit || 100);
				return ok({ updates: list, cursor: list.length ? list.at(-1)!.seq : String(after) });
			}
			fail('not_found', 'no such method');
		});
	}

	private watch(raw: Buffer, res: http.ServerResponse) {
		const after = Number(JSON.parse(raw.subarray(5).toString('utf8')).after ?? 0);
		res.writeHead(200, { 'content-type': 'application/connect+json' });
		if (this.noStream) {
			res.end(connectFrame({ error: { code: 'unavailable', message: 'no streams' } }, 2));
			return;
		}
		for (const update of this.updates.filter((u) => Number(u.seq) > after)) {
			res.write(connectFrame({ update }));
		}
		this.streams.add(res);
		const beat = setInterval(() => res.write(connectFrame({})), 1000);
		res.on('close', () => {
			clearInterval(beat);
			this.streams.delete(res);
		});
	}
}

async function until<T>(read: () => Promise<T> | T, ok: (value: T) => boolean, ms = 20_000) {
	const end = Date.now() + ms;
	let value = await read();
	while (!ok(value) && Date.now() < end) {
		await new Promise((r) => setTimeout(r, 200));
		value = await read();
	}
	expect(ok(value), JSON.stringify(value)).toBe(true);
	return value;
}

test.describe('agent reports (specs/014)', () => {
	let admin: Page;
	let kai: Page;
	const postgate = new FakePostgate();
	// Titles unique per run: a reused e2e database keeps the reports of earlier runs.
	const RUN = Date.now().toString(36);

	test.beforeAll(async ({ browser }) => {
		await postgate.start(4199);
		admin = await freshPage(browser);
		await login(admin, SEED.superadmin);
		await setMcp(admin, true, true, true);
		kai = await freshPage(browser);
		await login(kai, SEED.member);
		await sql(`update organizations set agent_access = true where id = 'org-demo'`);
		await sql(
			`update api_keys set revoked_at = $1 where user_id = 'u-kai' and revoked_at is null`,
			[Date.now()]
		);
	});

	test.afterAll(async () => {
		await setMcp(admin, true, false);
		await sql(`update organizations set agent_access = false where id = 'org-demo'`);
		await postgate.stop();
		await admin.close();
		await kai.close();
	});

	test('report_issue: switch, any key, retry, repeat, reopen, masking, cap (Q1, Q2, Q6, T008)', async ({
		baseURL
	}) => {
		const reader = await createKey(kai.request, [], `Melder ${RUN}`);

		// Switch off: not listed, not callable, no instruction line.
		await setMcp(admin, true, false);
		const off = await rpc(kai.request, reader.key, 'tools/list');
		expect(off.data.result.tools.map((t: { name: string }) => t.name)).not.toContain(
			'report_issue'
		);
		const offCall = await rpc(kai.request, reader.key, 'tools/call', {
			name: 'report_issue',
			arguments: { requestId: 'x', kind: 'bug', title: 't', text: 't' }
		});
		expect(offCall.data.error ?? offCall.data.result?.isError).toBeTruthy();
		const offInit = await rpc(kai.request, reader.key, 'initialize', {
			protocolVersion: '2025-06-18',
			capabilities: {},
			clientInfo: { name: 'raw-2025', version: '1' }
		});
		expect(offInit.data.result.instructions).not.toContain('report_issue');

		// On: listed for a read-only key, in name order, with the instruction line.
		await setMcp(admin, true, true);
		const on = await rpc(kai.request, reader.key, 'tools/list');
		const names = on.data.result.tools.map((t: { name: string }) => t.name);
		expect(names).toContain('report_issue');
		expect(names).toEqual([...names].sort());
		const onInit = await rpc(kai.request, reader.key, 'initialize', {
			protocolVersion: '2025-06-18',
			capabilities: {},
			clientInfo: { name: 'raw-2025', version: '1' }
		});
		expect(onInit.data.result.instructions).toContain('report_issue');

		const client = await modern(baseURL!, reader.key, 'e2e-agent');
		const before = (await call(client, 'whoami')).data.limits.writesLeftToday;
		const title = `get_day: Lücke ${RUN}`;
		const first = await call(client, 'report_issue', {
			requestId: 'r1',
			kind: 'bug',
			title,
			text: 'Zwei Einträge stoßen aneinander, get_day meldet trotzdem eine Lücke.',
			tool: 'get_day',
			arguments: { day: '2026-12-09' },
			result: { gaps: [{ start: '12:00', end: '12:30' }] }
		});
		expect(first.isError).toBeFalsy();
		expect(first.data).toMatchObject({ ok: true, repeated: false, count: 1, status: 'open' });
		expect(first.data.message).toContain(`#${first.data.number}`);
		const [row] = await sql(
			`select r.*, u.first_name, u.last_name, o.name as org from agent_reports r
			 join users u on u.id = r.user_id join organizations o on o.id = r.org_id where r.id = $1`,
			[first.data.id]
		);
		expect(row).toMatchObject({
			number: first.data.number,
			kind: 'bug',
			title,
			tool: 'get_day',
			status: 'open',
			count: 1,
			user_id: 'u-kai',
			org_id: 'org-demo',
			key_name: `Melder ${RUN}`,
			client: 'mcp/e2e-agent'
		});
		expect(row.person_name).toBe(`${row.first_name} ${row.last_name}`);
		expect(row.org_name).toBe(row.org);
		expect(row.key_prefix).toMatch(/^atk_[0-9a-f]{16}$/);
		expect(row.app_version).toBeTruthy();
		expect(row.arguments).toBe('{\n  "day": "2026-12-09"\n}');

		// A retry with the same request id: the first answer, nothing new.
		const retry = await call(client, 'report_issue', {
			requestId: 'r1',
			kind: 'bug',
			title: 'anders',
			text: 'anders'
		});
		expect(retry.data).toEqual(first.data);
		const sends = () =>
			sql(`select * from agent_report_sends where report_id = $1 order by at, id`, [first.data.id]);
		expect(await sends()).toHaveLength(1);

		// The same kind and title (case and spacing aside) counts on the report.
		const repeat = await call(client, 'report_issue', {
			requestId: 'r2',
			kind: 'bug',
			title: `  GET_DAY:   lücke ${RUN} `,
			text: 'Wieder, diesmal am Nachmittag.'
		});
		expect(repeat.data).toMatchObject({
			ok: true,
			number: first.data.number,
			repeated: true,
			count: 2
		});
		// Closed meanwhile: a repeat opens it again.
		await sql(`update agent_reports set status = 'done', closed_at = $2 where id = $1`, [
			first.data.id,
			Date.now()
		]);
		const reopen = await call(client, 'report_issue', {
			requestId: 'r3',
			kind: 'bug',
			title,
			text: 'Noch immer.'
		});
		expect(reopen.data).toMatchObject({ repeated: true, count: 3 });
		const [reopened] = await sql(`select status, closed_at from agent_reports where id = $1`, [
			first.data.id
		]);
		expect(reopened).toEqual({ status: 'open', closed_at: null });
		const history = await sends();
		expect(history.map((s) => [s.repeat, s.reopened, s.text])).toEqual([
			[false, false, null],
			[true, false, 'Wieder, diesmal am Nachmittag.'],
			[true, true, 'Noch immer.']
		]);

		// Secrets are masked before they are stored.
		const secret = await call(client, 'report_issue', {
			requestId: 'r4',
			kind: 'note',
			title: `Schlüssel im Text ${RUN}`,
			text: `Ich habe ${reader.key} benutzt.`,
			result: { headers: { authorization: `Bearer ${reader.key}` } }
		});
		const [masked] = await sql(`select text, result from agent_reports where id = $1`, [
			secret.data.id
		]);
		// atk_<16 hex lookup>_<secret>
		const lookup = reader.key.slice(4, 20);
		const secretPart = reader.key.slice(21);
		expect(masked.text).toBe(`Ich habe atk_${lookup}_*** benutzt.`);
		expect(masked.result).not.toContain(secretPart);

		// Lengths are refused with the limit, nothing stored.
		const long = await call(client, 'report_issue', {
			requestId: 'r5',
			kind: 'idea',
			title: 'x'.repeat(121),
			text: 'zu lang'
		});
		expect(long.isError).toBe(true);
		expect(long.data).toMatchObject({ ok: false, reason: 'invalid', max: 120 });

		// Six sends a day in the e2e server (r1–r4 count four); writes stay untouched.
		for (const id of ['r6', 'r7']) {
			const ok = await call(client, 'report_issue', {
				requestId: id,
				kind: 'idea',
				title: `Wunsch ${id} ${RUN}`,
				text: 'Wäre hilfreich.'
			});
			expect(ok.data.ok).toBe(true);
		}
		const capped = await call(client, 'report_issue', {
			requestId: 'r8',
			kind: 'idea',
			title: `Wunsch r8 ${RUN}`,
			text: 'Eins zu viel.'
		});
		expect(capped.isError).toBe(true);
		expect(capped.data).toMatchObject({ ok: false, reason: 'limit', limit: 6 });
		expect(capped.data.message).toContain('Meldungen');
		expect((await call(client, 'whoami')).data.limits.writesLeftToday).toBe(before);
		await client.close();

		// The 2025 era sends the same way (another key: its own budget).
		const other = await createKey(kai.request, ['describe'], `Melder 2025 ${RUN}`);
		const raw = await rpc(
			kai.request,
			other.key,
			'tools/call',
			{
				name: 'report_issue',
				arguments: {
					requestId: 'raw-1',
					kind: 'note',
					title: `Beschreibung unklar ${RUN}`,
					text: 'list_changes: hint missverständlich.'
				}
			},
			{ 'user-agent': 'claude-code/2.1' }
		);
		expect(raw.data.result.structuredContent).toMatchObject({ ok: true, repeated: false });
		const [rawRow] = await sql(`select client from agent_reports where id = $1`, [
			raw.data.result.structuredContent.id
		]);
		expect(rawRow.client).toBe('mcp/claude-code');
	});

	test('the developer is notified of new and reopened reports only (T016)', async ({ baseURL }) => {
		const { key } = await createKey(kai.request, [], `Benachrichtigung ${RUN}`);
		const client = await modern(baseURL!, key);
		const title = `Benachrichtige mich ${RUN}`;
		const sent = await call(client, 'report_issue', {
			requestId: 'n1',
			kind: 'bug',
			title,
			text: 'eins'
		});
		const notices = () =>
			sql(
				`select user_id, type, data, link from notifications
				 where dedupe_key like 'agent-report:%' and cast(data->>'number' as text) = $1 order by created_at, id`,
				[String(sent.data.number)]
			);
		expect(await notices()).toEqual([
			{
				user_id: 'usr-superadmin',
				type: 'agentReport.received',
				data: { number: sent.data.number, title },
				link: `/admin/agent-reports?report=${sent.data.id}`
			}
		]);
		await call(client, 'report_issue', { requestId: 'n2', kind: 'bug', title, text: 'zwei' });
		expect(await notices()).toHaveLength(1);
		const closed = await api(admin.request, 'agentReports.setStatus', {
			id: sent.data.id,
			status: 'discarded'
		});
		expect(closed.status).toBe(200);
		await call(client, 'report_issue', { requestId: 'n3', kind: 'bug', title, text: 'drei' });
		expect((await notices()).map((n) => n.type)).toEqual([
			'agentReport.received',
			'agentReport.reopened'
		]);
		await client.close();
	});

	test('postgate: submit, local status, repeat, outage, lost answer (specs/016 US1, US2)', async ({
		baseURL
	}) => {
		const { key } = await createKey(kai.request, ['describe'], `postgate ${RUN}`);
		const client = await modern(baseURL!, key);
		const send = async (requestId: string, title: string, text = 'Text', extra: Json = {}) =>
			(await call(client, 'report_issue', { requestId, kind: 'bug', title, text, ...extra })).data;
		const jobs = (id: string) =>
			sql(`select action, attempts, last_error from agent_report_jobs where report_id = $1`, [id]);
		const report = async (id: string) =>
			(await sql(`select * from agent_reports where id = $1`, [id]))[0];

		// A report becomes a ticket with the fields of contracts/postgate.md.
		const x = await send('p1', `Erste Meldung ${RUN}`, 'Text mit ~~~~ Zaun', {
			tool: 'get_day',
			arguments: { day: '2026-12-09' },
			result: { gaps: [] }
		});
		const tx = await until(
			() => postgate.ticket(x.id),
			(t) => !!t
		);
		const [row] = await sql(
			`select r.person_name, r.app_version, r.key_prefix, o.name as org from agent_reports r
			 join organizations o on o.id = r.org_id where r.id = $1`,
			[x.id]
		);
		expect(tx!.body).toEqual({
			requestId: x.id,
			externalId: x.id,
			kind: 'KIND_BUG',
			source: 'SOURCE_AGENT',
			title: `Erste Meldung ${RUN}`,
			text: 'Text mit ~~~~ Zaun',
			reporter: { ref: 'u-kai', name: row.person_name },
			client: 'mcp/e2e-agent',
			appVersion: row.app_version,
			context: [
				{ name: 'report', value: `#${x.number}` },
				{ name: 'organisation', value: row.org },
				{ name: 'key', value: `postgate ${RUN} (${row.key_prefix}…)` },
				{ name: 'tool', value: 'get_day' },
				{ name: 'arguments', value: '{\n  "day": "2026-12-09"\n}' },
				{ name: 'result', value: '{\n  "gaps": []\n}' }
			]
		});
		expect(postgate.requests.every((r) => r.auth === 'Bearer pgk_e2e')).toBe(true);
		await until(
			() => report(x.id),
			(r) => r.postgate_ticket === tx!.id
		);
		expect((await report(x.id)).postgate_number).toBe(tx!.number);
		expect(await jobs(x.id)).toHaveLength(0);

		// The superadmin's status stays in ActaTempus: no call goes out.
		const before = postgate.requests.length;
		const done = await api(admin.request, 'agentReports.setStatus', {
			id: x.id,
			status: 'done',
			note: 'in Version 17 behoben'
		});
		expect(done.status).toBe(200);
		expect(await jobs(x.id)).toHaveLength(0);
		expect((await report(x.id)).status).toBe('done');

		// A repeat is appended (and reopens the report here; postgate reopens its ticket itself).
		await send('p2', `Erste Meldung ${RUN}`, 'Wieder da');
		await until(
			() => tx!.appends.length,
			(n) => n === 1
		);
		expect(postgate.requests.length).toBeGreaterThan(before);
		const appended = tx!.appends[0];
		expect(appended).toMatchObject({ ticketId: tx!.id, repeat: true });
		expect(appended.requestId).toMatch(new RegExp(`^${x.id}/\\d+$`));
		expect(appended.text).toMatch(
			/^Erneut gemeldet \(2×\) · \d\d\.\d\d\.\d{4} \d\d:\d\d\n\nWieder da$/
		);
		expect(tx!.repeats).toBe(1);
		expect((await report(x.id)).status).toBe('open');

		// postgate down: the agent still gets its number; the job waits with the error.
		postgate.failing = true;
		const y = await send('p3', `Während Ausfall ${RUN}`);
		expect(y.ok).toBe(true);
		const failed = await until(
			() => jobs(y.id),
			(j) => j.length === 1 && j[0].attempts >= 1 && !!j[0].last_error
		);
		expect(failed[0].last_error).toContain('unavailable');
		expect(failed[0].last_error).not.toContain('pgk_e2e');
		const listed = await api(admin.request, 'agentReports.list', { status: 'open' });
		expect(listed.data.forwardConfigured).toBe(true);
		expect(listed.data.reports.find((r: { id: string }) => r.id === y.id).forward).toBe('failed');
		const detail = await api(admin.request, 'agentReports.get', { id: y.id });
		expect(detail.data.jobs[0].lastError).toContain('unavailable');

		// Back up: the waiting job runs with the next kick, once.
		postgate.failing = false;
		await sql(`update agent_report_jobs set next_at = 0 where report_id = $1`, [y.id]);
		const z = await send('p4', `Nach Ausfall ${RUN}`);
		await until(
			() => [!!postgate.ticket(y.id), !!postgate.ticket(z.id)],
			(n) => n[0] && n[1]
		);

		// The answer of a submission gets lost: the retry sends the same request, one ticket.
		postgate.loseSubmit = true;
		const w = await send('p5', `Antwort verloren ${RUN}`);
		await until(
			() => jobs(w.id),
			(j) => j.length === 1 && j[0].attempts >= 1
		);
		postgate.loseSubmit = false;
		await sql(`update agent_report_jobs set next_at = 0 where report_id = $1`, [w.id]);
		await send('p6', `Noch eine ${RUN}`);
		await until(
			() => report(w.id),
			(r) => r.postgate_ticket !== null
		);
		expect(postgate.tickets.filter((t) => t.externalId === w.id)).toHaveLength(1);
		await client.close();
	});

	test('postgate feed: reply, status, forward, deletion, once, pull fallback (specs/016 US3)', async ({
		baseURL
	}) => {
		const { key } = await createKey(kai.request, ['describe'], `Feed ${RUN}`);
		const client = await modern(baseURL!, key);
		const send = async (requestId: string, title: string) =>
			(await call(client, 'report_issue', { requestId, kind: 'idea', title, text: 'Text' })).data;
		const report = async (id: string) =>
			(await sql(`select * from agent_reports where id = $1`, [id]))[0];
		const updates = (id: string) =>
			sql(
				`select kind, status, text, author, issue_url from agent_report_updates where report_id = $1 order by id`,
				[id]
			);
		const notices = (id: string) =>
			sql(
				`select user_id, type, data, link from notifications where dedupe_key like $1 order by created_at, id`,
				[`agent-report-update:${id}:%`]
			);
		const a = await send('f1', `Antworte mir ${RUN}`);
		const b = await send('f2', `Verwirf mich ${RUN}`);
		const c = await send('f3', `Lösch mich ${RUN}`);
		const [ta, tb, tc] = await until(
			() => [postgate.ticket(a.id), postgate.ticket(b.id), postgate.ticket(c.id)],
			(t) => t.every(Boolean)
		);

		// Every update arrives twice: it is applied once.
		postgate.echo = true;
		postgate.reply(ta!, 'Danke, ist in Arbeit.');
		await until(
			() => updates(a.id),
			(u) => u.length === 1
		);
		expect(await updates(a.id)).toEqual([
			{
				kind: 'reply',
				status: 'open',
				text: 'Danke, ist in Arbeit.',
				author: 'Dana',
				issue_url: null
			}
		]);
		await until(
			() => notices(a.id),
			(n) => n.length === 1
		);
		expect(await notices(a.id)).toEqual([
			{
				user_id: 'u-kai',
				type: 'agentReport.reply',
				data: {
					number: a.number,
					title: `Antworte mir ${RUN}`,
					status: 'open',
					text: 'Danke, ist in Arbeit.',
					author: 'Dana'
				},
				link: '/profile#my-agent-reports'
			}
		]);

		postgate.setStatus(ta!, 'STATUS_DONE', 'In Version 18 behoben.');
		postgate.forward(ta!, 'https://gitea.example/demo/acta-tempus/issues/77');
		await until(
			() => report(a.id),
			(r) => r.gitea_issue === 77
		);
		expect(await report(a.id)).toMatchObject({
			status: 'done',
			closed_by: null,
			gitea_url: 'https://gitea.example/demo/acta-tempus/issues/77'
		});
		expect((await updates(a.id)).map((u) => [u.kind, u.status, u.text])).toEqual([
			['reply', 'open', 'Danke, ist in Arbeit.'],
			['status', 'done', 'In Version 18 behoben.'],
			['forwarded', 'done', null]
		]);
		expect((await notices(a.id)).map((n) => [n.type, n.data.status, n.data.text])).toEqual([
			['agentReport.reply', 'open', 'Danke, ist in Arbeit.'],
			['agentReport.status', 'done', 'In Version 18 behoben.']
		]);
		postgate.echo = false;

		// Triage (NEW → OPEN) changes nothing here and says nothing: no line, no notice.
		postgate.setStatus(tb!, 'STATUS_OPEN');
		postgate.setStatus(tb!, 'STATUS_DECLINED');
		await until(
			() => report(b.id),
			(r) => r.status === 'discarded'
		);
		expect((await updates(b.id)).map((u) => [u.kind, u.status])).toEqual([['status', 'discarded']]);
		expect(await notices(b.id)).toHaveLength(1);

		// Deleted in postgate: discarded and marked; the same title again is a new report.
		const deleted = postgate.remove(tc!);
		await until(
			() => report(c.id),
			(r) => r.postgate_deleted_at !== null
		);
		expect((await report(c.id)).status).toBe('discarded');
		const again = await send('f4', `Lösch mich ${RUN}`);
		expect(again).toMatchObject({ repeated: false, count: 1 });
		expect(again.id).not.toBe(c.id);
		await until(
			() => postgate.ticket(again.id),
			(t) => !!t
		);
		expect(tc!.appends).toHaveLength(0);

		// The cursor is stored.
		const [cursor] = await sql(
			`select value from platform_settings where key = 'agentReports.postgateCursor'`
		);
		expect(Number(cursor.value.seq)).toBeGreaterThanOrEqual(Number(deleted.seq));

		// Without a stream the next kick pulls from the cursor.
		postgate.noStream = true;
		postgate.dropStreams();
		const pulls = postgate.pulls.length;
		postgate.reply(ta!, 'Nachtrag ohne Stream.');
		await send('f5', `Anstoß ${RUN}`);
		await until(
			() => updates(a.id),
			(u) => u.length === 4
		);
		expect(postgate.pulls.length).toBeGreaterThan(pulls);
		postgate.noStream = false;
		await client.close();
	});

	test('a person’s report with a screenshot goes to postgate in one call (US5, specs/016 US1)', async ({
		baseURL
	}) => {
		// Earlier tests flip the switches; earlier runs count against Kai's 20 a day.
		await setMcp(admin, true, true, true);
		await sql(
			`update agent_reports set created_at = created_at - 86400000 where source = 'person' and user_id = 'u-kai'`
		);
		const res = await kai.request.post('/api/reports', {
			multipart: {
				kind: 'bug',
				title: `Summe falsch ${RUN}`,
				text: 'Die Woche zeigt 41 statt 40 Stunden.',
				page: '/time?week=2026-W50',
				screenshot: { name: 'shot.png', mimeType: 'image/png', buffer: PNG }
			},
			headers: { origin: baseURL! }
		});
		expect(res.status()).toBe(200);
		const sent = await res.json();
		const ticket = await until(
			() => postgate.ticket(sent.id),
			(t) => !!t
		);
		await until(
			() => sql(`select id from agent_report_jobs where report_id = $1`, [sent.id]),
			(j) => j.length === 0
		);
		expect(ticket!.body).toMatchObject({
			requestId: sent.id,
			externalId: sent.id,
			kind: 'KIND_BUG',
			source: 'SOURCE_PERSON',
			title: `Summe falsch ${RUN}`,
			client: 'web',
			page: '/time?week=2026-W50',
			reporter: { ref: 'u-kai' }
		});
		expect(ticket!.body.browser).toBeTruthy();
		expect(Buffer.from(ticket!.body.screenshot, 'base64').equals(PNG)).toBe(true);
		expect(ticket!.body.context.map((c: { name: string }) => c.name)).toEqual([
			'report',
			'organisation'
		]);
		const row = (await sql(`select * from agent_reports where id = $1`, [sent.id]))[0];
		expect(row).toMatchObject({
			source: 'person',
			client: 'web',
			key_id: null,
			screenshot_type: 'image/png',
			screenshot_size: PNG.length,
			postgate_ticket: ticket!.id,
			postgate_number: ticket!.number
		});
	});
});

test.describe('master data over MCP (specs/015)', () => {
	let admin: Page;
	let nora: Page;
	let kai: Page;
	// Names unique per run: a reused e2e database keeps the rows of earlier runs.
	const RUN = Date.now().toString(36);
	const local = (ms: number) => new Date(ms).toLocaleString('sv-SE').replace(' ', 'T').slice(0, 16);

	test.beforeAll(async ({ browser }) => {
		admin = await freshPage(browser);
		await login(admin, SEED.superadmin);
		await setMcp(admin, true);
		nora = await freshPage(browser);
		await login(nora, SEED.orgadmin);
		kai = await freshPage(browser);
		await login(kai, SEED.member);
		await sql(`update organizations set agent_access = true where id = 'org-demo'`);
		await sql(
			`update api_keys set revoked_at = $1 where user_id in ('u-kai', 'u-nora') and revoked_at is null`,
			[Date.now()]
		);
		// Another organisation's customer and project: IDs an agent must not reach.
		await sql(
			`insert into organizations (id, name, slug, created_at)
			 values ('org-e2e-other', 'Andere Firma', 'e2e-andere-firma', $1) on conflict (id) do nothing`,
			[Date.now()]
		);
		await sql(
			`insert into projects (id, org_id, title, status, budget_hours)
			 values ('p-e2e-other', 'org-e2e-other', 'Fremdprojekt', 'active', 10) on conflict (id) do nothing`
		);
		await sql(
			`insert into customers (id, org_id, name, short_name, city, color, initials)
			 values ('cust-e2e-other', 'org-e2e-other', 'Fremdkunde', 'FK', '', '#3D5A73', 'FK')
			 on conflict (id) do nothing`
		);
		await sql(`delete from active_timers where user_id = 'u-nora'`);
	});

	test.afterAll(async () => {
		await sql(`update organizations set agent_access = false where id = 'org-demo'`);
		await admin.close();
		await nora.close();
		await kai.close();
	});

	test('the right "Stammdaten" only where the person manages master data (FR-021)', async ({
		baseURL
	}) => {
		const kaiOptions = await api(kai.request, 'apiKeys.options');
		expect(
			kaiOptions.data.organisations.find((o: { id: string }) => o.id === 'org-demo')
		).toMatchObject({ masterdataAllowed: false, unlimitedAllowed: false });
		const refused = await api(kai.request, 'apiKeys.create', {
			name: 'Stammdaten',
			orgId: 'org-demo',
			scopes: ['masterdata'],
			writeWindowDays: 14,
			expiresInDays: 30
		});
		expect(refused.status).toBe(403);
		const noLimit = await api(kai.request, 'apiKeys.create', {
			name: 'Unbegrenzt',
			orgId: 'org-demo',
			scopes: ['describe'],
			writeWindowDays: null,
			expiresInDays: 30
		});
		expect(noLimit.status).toBe(400);

		// Reading is for every key: the lists match the organisation.
		const reader = await createKey(kai.request, [], `Leser ${RUN}`);
		const readClient = await modern(baseURL!, reader.key);
		const customers = await call(readClient, 'list_customers');
		const expected = await sql(
			`select id from customers where org_id = 'org-demo' order by name, id`
		);
		expect(customers.data.customers.map((c: { id: string }) => c.id)).toEqual(
			expected.map((c) => c.id)
		);
		const activities = await call(readClient, 'list_activities');
		expect(activities.data.activities.length).toBeGreaterThan(0);
		const projects = await call(readClient, 'list_projects', { includeInactive: true, limit: 2 });
		expect(projects.data.projects).toHaveLength(2);
		expect(Object.keys(projects.data.projects[0])).toEqual(
			expect.arrayContaining([
				'customerId',
				'budgetHours',
				'bookedHours',
				'lead',
				'leadIsMe',
				'description',
				'descriptionCut',
				'agent'
			])
		);
		const next = await call(readClient, 'list_projects', {
			includeInactive: true,
			limit: 2,
			cursor: projects.data.nextCursor
		});
		expect(next.data.projects[0].id).not.toBe(projects.data.projects[0].id);
		const one = await call(readClient, 'get_project', { projectId: 'p-7211' });
		expect(one.data.project.id).toBe('p-7211');
		const foreign = await call(readClient, 'get_project', { projectId: 'p-e2e-other' });
		expect(foreign.data).toMatchObject({ ok: false, reason: 'not_found' });
		await readClient.close();

		// The org admin may grant it; the key then has the write tools, not the booking ones.
		const noraOptions = await api(nora.request, 'apiKeys.options');
		expect(
			noraOptions.data.organisations.find((o: { id: string }) => o.id === 'org-demo')
		).toMatchObject({ masterdataAllowed: true, unlimitedAllowed: false });
		const md = await createKey(nora.request, ['masterdata'], `Stammdaten ${RUN}`);
		const client = await modern(baseURL!, md.key);
		expect((await client.listTools()).tools.map((t) => t.name)).toEqual([
			'create_activity',
			'create_customer',
			'create_project',
			'get_day',
			'get_project',
			'list_activities',
			'list_changes',
			'list_customers',
			'list_entries',
			'list_projects',
			'revert_change',
			'update_activity',
			'update_customer',
			'update_project',
			'whoami'
		]);
		expect((await call(client, 'whoami')).data.rights).toEqual(['read', 'masterdata']);
		await client.close();

		// As a member, the same key only reads: rights follow the person's (FR-021).
		const [{ role }] = await sql(
			`select role from memberships where user_id = 'u-nora' and org_id = 'org-demo'`
		);
		await sql(
			`update memberships set role = 'member' where user_id = 'u-nora' and org_id = 'org-demo'`
		);
		try {
			const shrunk = await modern(baseURL!, md.key);
			const names = (await shrunk.listTools()).tools.map((t) => t.name);
			expect(names).toContain('list_customers');
			expect(names).not.toContain('create_customer');
			expect(names).not.toContain('revert_change');
			await shrunk.close();
		} finally {
			await sql(
				`update memberships set role = $1 where user_id = 'u-nora' and org_id = 'org-demo'`,
				[role]
			);
		}

		// "Agent-Zugriff" off stops the key.
		await sql(`update organizations set agent_access = false where id = 'org-demo'`);
		const stopped = await rpc(nora.request, md.key, 'tools/list');
		expect(stopped.status).toBe(401);
		await sql(`update organizations set agent_access = true where id = 'org-demo'`);
	});

	test('create, change, duplicate, history and undo (US3, US4)', async ({ baseURL }) => {
		const md = await createKey(nora.request, ['masterdata'], `Pflege ${RUN}`);
		const client = await modern(baseURL!, md.key, 'claude-code');

		const customer = await call(client, 'create_customer', {
			requestId: 'c-1',
			name: `Nordlicht Werke ${RUN}`,
			city: 'Kiel'
		});
		expect(customer.data).toMatchObject({
			ok: true,
			customer: {
				shortName: `NW${RUN[0]}`.toUpperCase(),
				city: 'Kiel',
				agent: { via: 'mcp/claude-code' }
			}
		});
		const customerId = customer.data.customer.id as string;
		// The same request again: the stored answer, nothing new.
		const again = await call(client, 'create_customer', {
			requestId: 'c-1',
			name: `Nordlicht Werke ${RUN}`
		});
		expect(again.data.customer.id).toBe(customerId);
		const duplicate = await call(client, 'create_customer', {
			requestId: 'c-2',
			name: `  nordlicht werke ${RUN.toUpperCase()} `
		});
		expect(duplicate.data).toMatchObject({ ok: false, reason: 'duplicate', id: customerId });

		const project = await call(client, 'create_project', {
			requestId: 'p-1',
			title: `Relaunch ${RUN}`,
			customerId,
			budgetHours: 120,
			lead: 'me',
			description: 'x'.repeat(400)
		});
		expect(project.data).toMatchObject({
			ok: true,
			project: {
				customer: `Nordlicht Werke ${RUN}`,
				status: 'active',
				billable: true,
				budgetHours: 120,
				bookedHours: 0,
				leadIsMe: true,
				lead: expect.stringContaining('Nora')
			}
		});
		const projectId = project.data.project.id as string;
		const listed = await call(client, 'list_projects', { customerId });
		expect(listed.data.projects).toHaveLength(1);
		expect(listed.data.projects[0]).toMatchObject({ descriptionCut: true });
		expect(listed.data.projects[0].description).toHaveLength(300);
		expect(
			(await call(client, 'get_project', { projectId })).data.project.description
		).toHaveLength(400);
		expect(
			(
				await call(client, 'create_project', {
					requestId: 'p-2',
					title: 'X',
					customerId: 'cust-e2e-other'
				})
			).data
		).toMatchObject({ ok: false, reason: 'not_found' });
		// Another organisation's rows stay out of reach, also by ID (FR-011, FR-023).
		for (const [i, [tool, args]] of (
			[
				['update_project', { projectId, customerId: 'cust-e2e-other' }],
				['update_project', { projectId: 'p-e2e-other', title: 'Meins' }],
				['update_customer', { customerId: 'cust-e2e-other', city: 'Kiel' }]
			] as const
		).entries()) {
			expect((await call(client, tool, { requestId: `f-${i}`, ...args })).data).toMatchObject({
				ok: false,
				reason: 'not_found'
			});
		}
		const [foreignAfter] = await sql(`select city from customers where id = 'cust-e2e-other'`);
		expect(foreignAfter.city).toBe('');
		expect(
			(await call(client, 'update_project', { requestId: 'p-3', projectId, title: ' ' })).data
		).toMatchObject({ ok: false, reason: 'invalid', field: 'title' });

		const activity = await call(client, 'create_activity', {
			requestId: 'a-1',
			name: `Workshop ${RUN}`,
			color: '#123456'
		});
		expect(activity.data).toMatchObject({ ok: true, activity: { color: '#123456' } });

		// A change: logged before → after, marked, revertible in the app's history.
		const changed = await call(client, 'update_project', {
			requestId: 'p-4',
			projectId,
			budgetHours: 80
		});
		expect(changed.data.project).toMatchObject({ budgetHours: 80, leadIsMe: true });
		const history = await api(nora.request, 'masterData.history', {
			entity: 'project',
			id: projectId
		});
		expect(history.data.map((r: { kind: string }) => r.kind)).toEqual(['updated', 'created']);
		expect(history.data[0]).toMatchObject({
			operationId: changed.data.operationId,
			via: 'mcp/claude-code',
			keyName: `Pflege ${RUN}`,
			before: { budgetHours: 120 },
			after: { budgetHours: 80 },
			revertible: true
		});
		const marker = await sql(`select agent_via from projects where id = $1`, [projectId]);
		expect(marker[0].agent_via).toBe('mcp/claude-code');

		const undone = await call(client, 'revert_change', {
			requestId: 'r-1',
			operationId: changed.data.operationId
		});
		expect(undone.data).toMatchObject({
			ok: true,
			projects: [{ id: projectId, budgetHours: 120 }]
		});
		expect(
			(
				await call(client, 'revert_change', {
					requestId: 'r-1b',
					operationId: undone.data.operationId
				})
			).data
		).toMatchObject({ ok: false, reason: 'invalid' });
		expect(
			(
				await call(client, 'revert_change', {
					requestId: 'r-2',
					operationId: changed.data.operationId
				})
			).data
		).toMatchObject({ ok: false, reason: 'changed_since' });

		// Changed since by someone else: refused.
		const later = await call(client, 'update_project', {
			requestId: 'p-5',
			projectId,
			status: 'paused'
		});
		await sql(`update projects set budget_hours = 99 where id = $1`, [projectId]);
		expect(
			(
				await call(client, 'revert_change', {
					requestId: 'r-3',
					operationId: later.data.operationId
				})
			).data
		).toMatchObject({ ok: false, reason: 'changed_since' });
		// As the agent left it again: the change goes back.
		await sql(`update projects set budget_hours = 120 where id = $1`, [projectId]);
		expect(
			(
				await call(client, 'revert_change', {
					requestId: 'r-3b',
					operationId: later.data.operationId
				})
			).data
		).toMatchObject({ ok: true, projects: [{ id: projectId, status: 'active' }] });

		// A created project in use stays; without the booking it goes.
		const day = Date.now() - 2 * DAY;
		const entry = await api(nora.request, 'entries.create', {
			projectId,
			startedAt: new Date(day).setHours(3, 0, 0, 0),
			durationSec: 1800,
			description: 'Auf dem neuen Projekt'
		});
		expect(entry.status).toBe(200);
		const inUse = await call(client, 'revert_change', {
			requestId: 'r-4',
			operationId: project.data.operationId
		});
		expect(inUse.data).toMatchObject({ ok: false, reason: 'referenced', entries: 1 });
		// The customer has the project: it stays too.
		expect(
			(
				await call(client, 'revert_change', {
					requestId: 'r-5',
					operationId: customer.data.operationId
				})
			).data
		).toMatchObject({ ok: false, reason: 'referenced', projects: 1 });
		await api(nora.request, 'entries.delete', { id: entry.data.id });
		const removed = await call(client, 'revert_change', {
			requestId: 'r-6',
			operationId: project.data.operationId
		});
		expect(removed.data).toMatchObject({
			ok: true,
			removed: [{ entity: 'project', id: projectId }]
		});
		expect(
			(
				await call(client, 'revert_change', {
					requestId: 'r-7',
					operationId: customer.data.operationId
				})
			).data
		).toMatchObject({ ok: true, removed: [{ entity: 'customer', id: customerId }] });
		expect(
			(
				await call(client, 'revert_change', {
					requestId: 'r-8',
					operationId: activity.data.operationId
				})
			).data
		).toMatchObject({ ok: true, removed: [{ entity: 'activity' }] });
		// The project's history stays after it is gone.
		const tomb = await sql(
			`select kind from master_data_changes where entity = 'project' and row_id = $1 order by seq`,
			[projectId]
		);
		expect(tomb.map((r) => r.kind)).toEqual([
			'created',
			'updated',
			'updated',
			'updated',
			'updated',
			'deleted'
		]);
		await client.close();
	});

	test('later changes, two agents at once, timers in use (FR-025, FR-032, FR-033)', async ({
		baseURL
	}) => {
		const md = await createKey(nora.request, ['masterdata'], `Folge ${RUN}`);
		const client = await modern(baseURL!, md.key);

		// Two agent changes, then a person sets the first one's result again:
		// the first change no longer goes back, though the row looks as it left it.
		const made = await call(client, 'create_activity', {
			requestId: 's-1',
			name: `Sequenz A ${RUN}`,
			color: '#123456'
		});
		const activityId = made.data.activity.id as string;
		const first = await call(client, 'update_activity', {
			requestId: 's-2',
			activityId,
			name: `Sequenz B ${RUN}`
		});
		await call(client, 'update_activity', {
			requestId: 's-3',
			activityId,
			name: `Sequenz C ${RUN}`
		});
		const saved = await api(nora.request, 'activities.update', {
			id: activityId,
			name: `Sequenz B ${RUN}`,
			color: '#123456'
		});
		expect(saved.status).toBe(200);
		const history = await api(nora.request, 'masterData.history', {
			entity: 'activity',
			id: activityId
		});
		expect(
			history.data.find((r: { operationId: string }) => r.operationId === first.data.operationId)
		).toMatchObject({ revertible: false });
		expect(
			(
				await call(client, 'revert_change', {
					requestId: 's-4',
					operationId: first.data.operationId
				})
			).data
		).toMatchObject({ ok: false, reason: 'changed_since' });

		// Two keys create the same name at the same moment: one wins.
		const other = await createKey(nora.request, ['masterdata'], `Zweiter ${RUN}`);
		const second = await modern(baseURL!, other.key);
		const both = await Promise.all(
			[client, second].map((c, i) =>
				call(c, 'create_activity', { requestId: `d-${i}`, name: `Gleichzeitig ${RUN}` })
			)
		);
		expect(both.map((r) => r.data.ok).sort()).toEqual([false, true]);
		expect(both.find((r) => !r.data.ok)!.data).toMatchObject({ reason: 'duplicate' });
		expect(
			await sql(`select id from activities where org_id = 'org-demo' and name = $1`, [
				`Gleichzeitig ${RUN}`
			])
		).toHaveLength(1);
		await second.close();

		// A running timer on a created activity keeps it.
		const timed = await call(client, 'create_activity', {
			requestId: 't-1',
			name: `Mit Timer ${RUN}`
		});
		const started = await api(nora.request, 'timer.start', {
			projectId: 'p-7211',
			activityId: timed.data.activity.id
		});
		expect(started.status).toBe(200);
		try {
			expect(
				(
					await call(client, 'revert_change', {
						requestId: 't-2',
						operationId: timed.data.operationId
					})
				).data
			).toMatchObject({ ok: false, reason: 'referenced', timers: 1 });
		} finally {
			await sql(`delete from active_timers where user_id = 'u-nora'`);
		}
		expect(
			(
				await call(client, 'revert_change', {
					requestId: 't-3',
					operationId: timed.data.operationId
				})
			).data
		).toMatchObject({ ok: true, removed: [{ entity: 'activity' }] });
		await client.close();
	});

	test('a personal organisation may write every past day (US1)', async ({ browser, baseURL }) => {
		const { page } = await register(browser, 'Fenster');
		const options = await api(page.request, 'apiKeys.options');
		const personal = options.data.organisations.find(
			(o: { kind: string }) => o.kind === 'personal'
		);
		expect(personal).toMatchObject({ unlimitedAllowed: true, masterdataAllowed: true });
		const created = await createKey(
			page.request,
			['describe', 'book', 'masterdata'],
			'Alles',
			personal.id,
			null
		);
		const stored = await sql(
			`select write_window_days, write_window_unlimited from api_keys where id = $1`,
			[created.id]
		);
		// The previous release reads 90 days at most (FR-005).
		expect(stored[0]).toEqual({ write_window_days: 90, write_window_unlimited: true });
		const listed = await api(page.request, 'apiKeys.list');
		expect(listed.data[0]).toMatchObject({ writeWindowDays: null, effectiveWindowDays: null });

		const client = await modern(baseURL!, created.key);
		const who = await call(client, 'whoami');
		expect(who.data.organisation.kind).toBe('personal');
		expect(who.data.writeWindow).toEqual({
			days: null,
			unlimited: true,
			from: null,
			to: who.data.today
		});
		const project = await call(client, 'create_project', {
			requestId: 'w-1',
			title: 'Altlasten'
		});
		expect(project.data.ok).toBe(true);
		const longAgo = new Date(Date.now() - 200 * DAY).setHours(9, 0, 0, 0);
		const old = await call(client, 'create_entry', {
			requestId: 'w-2',
			projectId: project.data.project.id,
			start: local(longAgo),
			end: local(longAgo + 60 * MIN),
			description: 'Nachgetragen'
		});
		expect(old.data).toMatchObject({ ok: true });
		await sql(`update time_entries set transferred = true where id = $1`, [old.data.entry.id]);
		expect(
			(
				await call(client, 'update_entry', {
					requestId: 'w-2b',
					id: old.data.entry.id,
					version: old.data.entry.version,
					start: local(longAgo + 30 * MIN)
				})
			).data
		).toMatchObject({ ok: false, reason: 'transferred' });
		const future = new Date(Date.now() + 2 * DAY).setHours(9, 0, 0, 0);
		expect(
			(
				await call(client, 'create_entry', {
					requestId: 'w-3',
					projectId: project.data.project.id,
					start: local(future),
					end: local(future + 60 * MIN)
				})
			).data
		).toMatchObject({ ok: false, reason: 'invalid' });

		// A pod of the previous release that sets 30 days keeps the flag: 30 days count.
		await sql(`update api_keys set write_window_days = 30 where id = $1`, [created.id]);
		expect((await call(client, 'whoami')).data.writeWindow).toMatchObject({
			days: 30,
			unlimited: false
		});
		await sql(`update api_keys set write_window_days = 90 where id = $1`, [created.id]);

		// Back to a number of days: the window has a lower bound again.
		await api(page.request, 'apiKeys.update', {
			id: created.id,
			writeWindowDays: 30
		});
		expect((await call(client, 'whoami')).data.writeWindow).toMatchObject({
			days: 30,
			unlimited: false
		});
		await client.close();
		await page.close();
	});
});
