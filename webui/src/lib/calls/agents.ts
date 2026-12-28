import { agentReports, apiKeys } from '#lib/api.js';
import type { ReportKind, ReportSource } from '#lib/agent/report.js';
import {
	ApiKeyScope as PbScope,
	ApiKeyState as PbState,
	ForwardState as PbForward,
	OrgKind as PbOrgKind,
	ReportKind as PbKind,
	ReportSource as PbSource,
	ReportStatus as PbStatus,
	ReportStatusFilter,
	UpdateKind as PbUpdateKind,
	type MyReportUpdate as PbMyUpdate,
	type ReportUpdate as PbUpdate
} from '#lib/gen/acta/agents/v1/agents_pb.js';
import type { ApiKeyScope, ApiKeyState, OrgKind } from '#lib/types.js';
import { ms, msOrNull, valueOf, word } from './wire.js';

// ── API keys (specs/013) ────────────────────────────────────────────────────

export interface ApiKey {
	id: string;
	name: string;
	/** `atk_` and the public half; never the secret. */
	prefix: string;
	orgId: string;
	orgName: string;
	scopes: ApiKeyScope[];
	/** Days back the key may write; `null`: unlimited (specs/015). */
	writeWindowDays: number | null;
	/** The same under the organisation's ceiling. */
	effectiveWindowDays: number | null;
	/** `null`: no end. */
	expiresAt: number | null;
	lastUsedAt: number | null;
	state: ApiKeyState;
	/** Why an `inactive` key does not work: the last part of the key of its text. */
	inactiveReason: string | null;
	/** Of a program that signed in: the host of its web site, empty on the own computer. */
	program: string | null;
}

/** An organisation a key can be made for, and what it may do there. */
export interface KeyOrganisation {
	id: string;
	name: string;
	kind: OrgKind;
	allowed: boolean;
	/** Longest write window in days. */
	ceiling: number;
	/** "Unbegrenzt" may be chosen (personal organisation, specs/015). */
	unlimitedAllowed: boolean;
	/** The right "Stammdaten" may be granted (specs/015). */
	masterdataAllowed: boolean;
}

/** The person's own keys, newest first, also revoked and expired ones. */
export async function listApiKeys(): Promise<ApiKey[]> {
	return (await apiKeys.list({})).keys.map((k) => ({
		id: k.id,
		name: k.name,
		prefix: k.prefix,
		orgId: k.orgId,
		orgName: k.orgName,
		scopes: k.scopes.flatMap((s) => word<ApiKeyScope>(PbScope, s) ?? []),
		writeWindowDays: k.writeWindowDays ?? null,
		effectiveWindowDays: k.effectiveWindowDays ?? null,
		expiresAt: msOrNull(k.expiresAt),
		lastUsedAt: msOrNull(k.lastUsedAt),
		state: word(PbState, k.state) ?? 'inactive',
		inactiveReason: k.inactiveReason ?? null,
		program: k.program ?? null
	}));
}

/** `mcpEnabled`: the platform's switch; while it is off no key works. */
export async function apiKeyOptions(): Promise<{
	organisations: KeyOrganisation[];
	mcpEnabled: boolean;
}> {
	const res = await apiKeys.options({});
	return {
		organisations: res.organisations.map((o) => ({
			id: o.id,
			name: o.name,
			kind: word(PbOrgKind, o.kind) ?? 'team',
			allowed: o.allowed,
			ceiling: o.ceiling,
			unlimitedAllowed: o.unlimitedAllowed,
			masterdataAllowed: o.masterdataAllowed
		})),
		mcpEnabled: res.mcpEnabled
	};
}

export interface ApiKeyInput {
	name: string;
	scopes: ApiKeyScope[];
	/** `null`: unlimited. */
	writeWindowDays: number | null;
}

const toScopes = (scopes: ApiKeyScope[]) => scopes.map((s) => valueOf(PbScope, s));

/**
 * Resolves to the whole key: the server keeps only its hash, so this is the one time to see it.
 * `expiresInDays: null`: no end.
 */
export async function createApiKey(
	input: ApiKeyInput & { orgId: string; expiresInDays: number | null }
): Promise<string> {
	const { key } = await apiKeys.create({
		...input,
		scopes: toScopes(input.scopes),
		writeWindowDays: input.writeWindowDays ?? undefined,
		expiresInDays: input.expiresInDays ?? 0,
		neverExpires: input.expiresInDays === null
	});
	return key;
}

export async function updateApiKey(id: string, input: ApiKeyInput): Promise<void> {
	await apiKeys.update({
		id,
		name: input.name,
		scopes: toScopes(input.scopes),
		writeWindowDays: input.writeWindowDays ?? undefined,
		writeWindowUnlimited: input.writeWindowDays === null
	});
}

export async function revokeApiKey(id: string): Promise<void> {
	await apiKeys.revoke({ id });
}

// ── Programs that sign in by themselves (specs/024) ─────────────────────────

/** What a program sent along in the address, under the names of OAuth. */
export interface ProgramAsk {
	clientId: string;
	redirectUri: string;
	responseType: string;
	codeChallenge: string;
	codeChallengeMethod: string;
	scope: string;
	state: string;
	resource: string;
	device: string;
}

export function programAsk(query: URLSearchParams): ProgramAsk {
	const said = (name: string) => query.get(name) ?? '';
	return {
		clientId: said('client_id'),
		redirectUri: said('redirect_uri'),
		responseType: said('response_type'),
		codeChallenge: said('code_challenge'),
		codeChallengeMethod: said('code_challenge_method'),
		scope: said('scope'),
		state: said('state'),
		resource: said('resource'),
		device: said('device')
	};
}

export interface Program {
	/** What it calls itself; anybody can use any name. */
	name: string;
	/** Where it leads back to; empty: the own computer. */
	host: string;
	scopes: ApiKeyScope[];
	/** On until the person changes them. */
	suggested: ApiKeyScope[];
	refuseUrl: string;
}

export async function askProgram(ask: ProgramAsk): Promise<Program> {
	const { name, host, scopes, suggested, refuseUrl } = await apiKeys.askProgram({ ask });
	const words = (list: PbScope[]) => list.flatMap((s) => word<ApiKeyScope>(PbScope, s) ?? []);
	return { name, host, scopes: words(scopes), suggested: words(suggested), refuseUrl };
}

/** Resolves to the way back to the program. */
export async function allowProgram(
	ask: ProgramAsk,
	yes: { name: string; orgId: string; scopes: ApiKeyScope[] }
): Promise<string> {
	return (await apiKeys.allowProgram({ ask, ...yes, scopes: toScopes(yes.scopes) })).redirectUrl;
}

// ── Reports (specs/014, specs/016) ──────────────────────────────────────────

export type ReportStatus = 'open' | 'done' | 'discarded';

export interface ReportListItem {
	id: string;
	number: number;
	source: ReportSource;
	kind: ReportKind;
	title: string;
	status: ReportStatus;
	/** Sends including the first. */
	count: number;
	client: string;
	personName: string;
	orgName: string | null;
	page: string | null;
	screenshot: boolean;
	lastAt: number;
	giteaIssue: number | null;
	postgateNumber: number | null;
	/** How far it is on its way to postgate. */
	forward: 'none' | 'pending' | 'failed' | 'done';
}

export interface ReportList {
	/** Last sent first, at most 200. */
	reports: ReportListItem[];
	/** Of all reports, whatever the filter. */
	counts: Record<ReportStatus, number>;
	forwardConfigured: boolean;
}

/** Superadmins only, as everything here but `listMyReports`. */
export async function listReports(filter: {
	status: ReportStatus | 'all';
	kind?: ReportKind;
	source?: ReportSource;
}): Promise<ReportList> {
	const res = await agentReports.list({
		status: valueOf(ReportStatusFilter, filter.status),
		kind: valueOf(PbKind, filter.kind),
		source: valueOf(PbSource, filter.source)
	});
	return {
		reports: res.reports.map((r) => ({
			id: r.id,
			number: r.number,
			source: word(PbSource, r.source) ?? 'agent',
			kind: word(PbKind, r.kind) ?? 'note',
			title: r.title,
			status: word(PbStatus, r.status) ?? 'open',
			count: r.count,
			client: r.client,
			personName: r.personName,
			orgName: r.orgName ?? null,
			page: r.page ?? null,
			screenshot: r.screenshot,
			lastAt: ms(r.lastAt),
			giteaIssue: r.giteaIssue ?? null,
			postgateNumber: r.postgateNumber ?? null,
			forward: word(PbForward, r.forward) ?? 'none'
		})),
		counts: {
			open: res.counts?.open ?? 0,
			done: res.counts?.done ?? 0,
			discarded: res.counts?.discarded ?? 0
		},
		forwardConfigured: res.forwardConfigured
	};
}

/** What postgate told about a report (specs/016 FR-008). */
export interface ReportUpdate {
	kind: 'reply' | 'status' | 'forwarded' | 'deleted';
	/** The report's status after it. */
	status: ReportStatus;
	text: string | null;
	author: string | null;
	at: number;
}

const toUpdate = (u: PbUpdate | PbMyUpdate): ReportUpdate => ({
	kind: word(PbUpdateKind, u.kind) ?? 'status',
	status: word(PbStatus, u.status) ?? 'open',
	text: u.text ?? null,
	author: u.author ?? null,
	at: ms(u.at)
});

/** What an agent called and got, as it wrote it. */
interface ReportedCall {
	tool: string | null;
	arguments: string | null;
	result: string | null;
}

const toCall = (c: { tool?: string; arguments?: string; result?: string }): ReportedCall => ({
	tool: c.tool ?? null,
	arguments: c.arguments ?? null,
	result: c.result ?? null
});

export interface Report extends ReportedCall {
	id: string;
	number: number;
	source: ReportSource;
	kind: ReportKind;
	title: string;
	text: string;
	status: ReportStatus;
	/** The developers' note; the person never sees it. */
	note: string | null;
	closedAt: number | null;
	closedByName: string | null;
	personName: string;
	orgName: string | null;
	keyName: string | null;
	keyPrefix: string | null;
	client: string;
	appVersion: string;
	count: number;
	createdAt: number;
	lastAt: number;
	giteaIssue: number | null;
	giteaUrl: string | null;
	postgateNumber: number | null;
	postgateDeletedAt: number | null;
	page: string | null;
	browser: string | null;
	/** The image is at `/api/reports/<id>/screenshot`. */
	screenshot: boolean;
	/** Sent again since, oldest first. */
	repeats: (ReportedCall & { at: number; reopened: boolean; text: string | null })[];
	/** What still waits on its way to postgate. */
	jobs: { attempts: number; lastError: string | null }[];
	updates: (ReportUpdate & { issueUrl: string | null })[];
	forwardConfigured: boolean;
}

export async function getReport(id: string): Promise<Report> {
	const r = await agentReports.get({ id });
	return {
		...toCall(r),
		id: r.id,
		number: r.number,
		source: word(PbSource, r.source) ?? 'agent',
		kind: word(PbKind, r.kind) ?? 'note',
		title: r.title,
		text: r.text,
		status: word(PbStatus, r.status) ?? 'open',
		note: r.note ?? null,
		closedAt: msOrNull(r.closedAt),
		closedByName: r.closedByName ?? null,
		personName: r.personName,
		orgName: r.orgName ?? null,
		keyName: r.keyName ?? null,
		keyPrefix: r.keyPrefix ?? null,
		client: r.client,
		appVersion: r.appVersion,
		count: r.count,
		createdAt: ms(r.createdAt),
		lastAt: ms(r.lastAt),
		giteaIssue: r.giteaIssue ?? null,
		giteaUrl: r.giteaUrl ?? null,
		postgateNumber: r.postgateNumber ?? null,
		postgateDeletedAt: msOrNull(r.postgateDeletedAt),
		page: r.page ?? null,
		browser: r.browser ?? null,
		screenshot: r.screenshotType !== undefined,
		repeats: r.sends
			.filter((s) => s.repeat)
			.map((s) => ({ ...toCall(s), at: ms(s.at), reopened: s.reopened, text: s.text ?? null })),
		jobs: r.jobs.map((j) => ({ attempts: j.attempts, lastError: j.lastError ?? null })),
		updates: r.updates.map((u) => ({ ...toUpdate(u), issueUrl: u.issueUrl ?? null })),
		forwardConfigured: r.forwardConfigured
	};
}

/** Closes or reopens a report, here and not in postgate. An empty note keeps the one it has. */
export async function setReportStatus(
	id: string,
	status: ReportStatus,
	note: string
): Promise<void> {
	await agentReports.setStatus({ id, status: valueOf(PbStatus, status), note });
}

export async function deleteReport(id: string): Promise<void> {
	await agentReports.remove({ id });
}

/** A report as the person sees it: without the developers' note and their issue. */
export interface MyReport extends ReportedCall {
	id: string;
	number: number;
	kind: ReportKind;
	title: string;
	text: string;
	status: ReportStatus;
	/** The key an agent sent it with; `null`: from the user menu. */
	keyName: string | null;
	createdAt: number;
	count: number;
	page: string | null;
	screenshot: boolean;
	updates: ReportUpdate[];
}

/** The person's own reports and those sent with their keys, the newest 50. */
export async function listMyReports(): Promise<MyReport[]> {
	return (await agentReports.mine({})).reports.map((r) => ({
		...toCall(r),
		id: r.id,
		number: r.number,
		kind: word(PbKind, r.kind) ?? 'note',
		title: r.title,
		text: r.text,
		status: word(PbStatus, r.status) ?? 'open',
		keyName: r.keyName ?? null,
		createdAt: ms(r.createdAt),
		count: r.count,
		page: r.page ?? null,
		screenshot: r.screenshot,
		updates: r.updates.map(toUpdate)
	}));
}
