import { entries, errorText } from '#lib/api.js';
import {
	ChangeKind,
	SummaryDimension,
	type Entry as PbEntry,
	type EntryChange as PbEntryChange,
	type EntrySnapshot as PbEntrySnapshot
} from '#lib/gen/acta/entries/v1/entries_pb.js';
import type { TimeEntry } from '#lib/types.js';
import { dayToDate, instant, ms, msOrNull, word } from './wire.js';

export function toEntry(e: PbEntry): TimeEntry {
	return {
		id: e.id,
		userId: e.userId,
		projectId: e.projectId,
		activityId: e.activityId ?? null,
		date: dayToDate(e.date),
		startedAt: ms(e.startedAt),
		durationSec: e.durationSec,
		description: e.description,
		billable: e.billable,
		transferred: e.transferred,
		version: e.version,
		agentVia: e.agentVia ?? null,
		documentCount: e.documentCount
	};
}

/** The own entries that start in [from, to), by start; at most 43 days. */
export async function listEntries(from: number | Date, to: number | Date): Promise<TimeEntry[]> {
	return (await entries.list({ from: instant(from), to: instant(to) })).entries.map(toEntry);
}

export type Dimension = 'day' | 'person' | 'project' | 'activity';

export interface SummaryRow {
	/** YYYY-MM-DD */
	day: string | null;
	userId: string | null;
	projectId: string | null;
	activityId: string | null;
	durationSec: number;
	billableSec: number;
	count: number;
	lastStartedAt: number | null;
	agentVia: string | null;
}

const DIMENSION: Record<Dimension, SummaryDimension> = {
	day: SummaryDimension.DAY,
	person: SummaryDimension.PERSON,
	project: SummaryDimension.PROJECT,
	activity: SummaryDimension.ACTIVITY
};

/**
 * Sums instead of entries, for pages that show no entries. `spentByProject`
 * (with `spent`): seconds per project over all time and all people.
 */
export async function summarize(ask: {
	by?: Dimension[];
	from?: number | Date;
	to?: number | Date;
	mine?: boolean;
	spent?: boolean;
}): Promise<{ rows: SummaryRow[]; spentByProject: Record<string, number> }> {
	const res = await entries.summary({
		by: (ask.by ?? []).map((d) => DIMENSION[d]),
		from: ask.from === undefined ? undefined : instant(ask.from),
		to: ask.to === undefined ? undefined : instant(ask.to),
		mine: ask.mine,
		spent: ask.spent
	});
	return {
		rows: res.rows.map((r) => ({
			day: r.day ?? null,
			userId: r.userId ?? null,
			projectId: r.projectId ?? null,
			activityId: r.activityId ?? null,
			durationSec: r.durationSec,
			billableSec: r.billableSec,
			count: r.count,
			lastStartedAt: msOrNull(r.lastStartedAt),
			agentVia: r.agentVia ?? null
		})),
		spentByProject: Object.fromEntries(res.spent.map((s) => [s.projectId, s.spentSec]))
	};
}

export interface NewEntry {
	id?: string;
	projectId: string;
	activityId?: string | null;
	startedAt?: number;
	durationSec: number;
	description?: string;
	billable?: boolean;
}

/** Books an entry for oneself; resolves to its id. */
export async function createEntry(entry: NewEntry): Promise<string> {
	const { id } = await entries.create({
		...entry,
		activityId: entry.activityId ?? undefined,
		startedAt: entry.startedAt === undefined ? undefined : instant(entry.startedAt)
	});
	return id;
}

/** Changes what is given; `activityId: null` takes the activity away. */
export async function updateEntry(
	id: string,
	patch: Partial<Omit<NewEntry, 'id'>> & { version?: number }
): Promise<void> {
	await entries.update({
		...patch,
		id,
		activityId: patch.activityId === null ? '' : patch.activityId,
		startedAt: patch.startedAt === undefined ? undefined : instant(patch.startedAt)
	});
}

export async function deleteEntry(id: string): Promise<void> {
	await entries.delete({ id });
}

/** An entry as it was before or after a change. */
export type EntrySnapshot = Pick<
	TimeEntry,
	| 'projectId'
	| 'activityId'
	| 'startedAt'
	| 'durationSec'
	| 'description'
	| 'billable'
	| 'transferred'
>;

export interface EntryChange {
	/** The order of the changes. */
	seq: number;
	/** Changes of one action share it; `revertOperation` takes it. */
	operationId: string;
	kind: 'created' | 'updated' | 'deleted';
	at: number;
	/** `app`, `timer` or `mcp/<client>`. */
	via: string;
	/** The API key's name, for an agent's change. */
	keyName: string | null;
	actorName: string | null;
	/** The operation this one took back. */
	revertOf: string | null;
	before: EntrySnapshot | null;
	after: EntrySnapshot | null;
	revertible: boolean;
}

function toSnapshot(s: PbEntrySnapshot): EntrySnapshot {
	return {
		projectId: s.projectId,
		activityId: s.activityId ?? null,
		startedAt: ms(s.startedAt),
		durationSec: s.durationSec,
		description: s.description,
		billable: s.billable,
		transferred: s.transferred
	};
}

function toChange(c: PbEntryChange): EntryChange {
	return {
		seq: c.seq,
		operationId: c.operationId,
		kind: word(ChangeKind, c.kind) ?? 'updated',
		at: ms(c.at),
		via: c.via,
		keyName: c.keyName ?? null,
		actorName: c.actorName ?? null,
		revertOf: c.revertOf ?? null,
		before: c.before ? toSnapshot(c.before) : null,
		after: c.after ? toSnapshot(c.after) : null,
		revertible: c.revertible
	};
}

/** The changes of an entry, newest first (specs/013 US5). */
export async function entryHistory(id: string): Promise<EntryChange[]> {
	return (await entries.history({ id })).changes.map(toChange);
}

const CHANGED_SINCE = 'changed_since:';

/**
 * Takes back one operation of an agent. Nothing happens when entries of it
 * changed since: the answer names them.
 */
export async function revertOperation(operationId: string): Promise<{ changedSince: string[] }> {
	try {
		await entries.revert({ operationId });
		return { changedSince: [] };
	} catch (err) {
		const message = errorText(err);
		if (!message.startsWith(CHANGED_SINCE)) throw err;
		return { changedSince: message.slice(CHANGED_SINCE.length).split(',').filter(Boolean) };
	}
}

/** Takes back what agents changed on a day (YYYY-MM-DD). */
export async function revertAgentDay(
	day: string
): Promise<{ operations: number; skippedEntries: string[] }> {
	const { reverted, skipped } = await entries.revertAgentDay({ day });
	return { operations: reverted, skippedEntries: [...new Set(skipped.map((s) => s.entryId))] };
}
