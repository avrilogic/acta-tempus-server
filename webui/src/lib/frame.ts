/**
 * What every page builds on: who is signed in, the active organisation, its
 * master data and people, today's clock. Loaded once at the start and again by
 * `refreshAll()`; no page waits for it. `renewFrame()` brings in what others
 * changed.
 */
import { Code, ConnectError } from '@connectrpc/connect';
import { loadToday, type Today } from './calls/attendance.js';
import { listEntries } from './calls/entries.js';
import { loadMasterData, type MasterData } from './calls/master-data.js';
import { listPeople, loadMe, type Me } from './calls/session.js';
import { onRefresh } from './refresh.svelte.js';
import type { TimeEntry, User } from './types.js';

export interface OrgData extends MasterData, Partial<Today> {
	users: User[];
	/** The own entries around today: where the last one ended (header clock, timer dialog). */
	recentEntries: TimeEntry[];
}

const NOTHING: OrgData = {
	customers: [],
	projects: [],
	activities: [],
	users: [],
	recentEntries: []
};

let me: Promise<Me | null> | null = null;
let org: Promise<OrgData> | null = null;

/** When `me` was asked for. */
let askedAt = 0;
/** So long a frame serves the next pages without another look at the server. */
const SERVES_MS = 30_000;

export function clearFrame(): void {
	me = null;
	org = null;
}
onRefresh(clearFrame);

/** The clock, the hours and the absences of today are part of the frame. */
export function frameIsFromAnotherDay(): boolean {
	return me !== null && new Date(askedAt).toDateString() !== new Date().toDateString();
}

function aroundToday(): Promise<TimeEntry[]> {
	const today = new Date();
	const day = (n: number) => new Date(today.getFullYear(), today.getMonth(), today.getDate() + n);
	return listEntries(day(-1), day(2));
}

/** The answer of the sign-in says the same as `Me`: no second call. */
export function signedInAs(answer: Me): void {
	clearFrame();
	me = Promise.resolve(answer);
	askedAt = Date.now();
}

/** `null` without a session. */
function askMe(): Promise<Me | null> {
	return loadMe().catch((err) => {
		if (ConnectError.from(err).code === Code.Unauthenticated) return null;
		throw err;
	});
}

/** Who is signed in; `null` for a visitor. */
export function frameMe(): Promise<Me | null> {
	if (me) return me;
	askedAt = Date.now();
	const asked = askMe().catch((err) => {
		if (me === asked) me = null; // the next page tries again
		throw err;
	});
	return (me = asked);
}

async function askOrg(): Promise<OrgData> {
	const [data, users, today, recentEntries] = await Promise.all([
		loadMasterData(),
		listPeople(),
		loadToday(),
		aroundToday()
	]);
	return { ...data, users, ...today, recentEntries };
}

export function frameOrg(orgId: string | null): Promise<OrgData> {
	if (!orgId) return Promise.resolve(NOTHING);
	const asked = (org ??= askOrg().catch((err) => {
		if (org === asked) org = null;
		throw err;
	}));
	return asked;
}

/**
 * Asks again behind the page when the frame has served its time: colleagues,
 * settings and a new day come without an event. Resolves to true when there is
 * a newer frame to show.
 */
export async function renewFrame(): Promise<boolean> {
	const before = me;
	if (!before || (Date.now() - askedAt < SERVES_MS && !frameIsFromAnotherDay())) return false;
	if (!(await before)) return false; // a visitor
	const now = Date.now();
	const newMe = await askMe();
	const newOrg = newMe?.currentUser.orgId ? await askOrg() : null;
	// A change or a sign-out in the meantime knows better.
	if (me !== before) return false;
	me = Promise.resolve(newMe);
	org = newOrg && Promise.resolve(newOrg);
	askedAt = now;
	return true;
}
