import { attendance } from '#lib/api.js';
import {
	AbsenceKind,
	AbsenceType,
	DayHint as PbDayHint,
	ModeSource as PbModeSource,
	RecordingMode as PbRecordingMode,
	RecordType,
	ResolveAction,
	type AttendanceDay as PbDay,
	type AttendanceRecord as PbRecord,
	type WorkAbsence as PbAbsence
} from '#lib/gen/acta/worktime/v1/worktime_pb.js';
import type {
	AttendanceDay,
	AttendanceRecord,
	DayHint,
	ModeSource,
	RecordingMode,
	WorkAbsence
} from '#lib/types.js';
import { dayToDate, instant, ms, msOrNull, valueOf, word } from './wire.js';

export function toRecord(r: PbRecord): AttendanceRecord {
	return {
		id: r.id,
		userId: r.userId,
		orgId: r.orgId,
		date: dayToDate(r.date),
		type: word(RecordType, r.type) ?? 'work',
		clockedIn: ms(r.clockedIn),
		clockedOut: msOrNull(r.clockedOut),
		note: r.note,
		unresolved: r.unresolved,
		createdAt: ms(r.createdAt),
		updatedAt: ms(r.updatedAt)
	};
}

export function toAbsence(a: PbAbsence): WorkAbsence {
	return {
		id: a.id,
		orgId: a.orgId,
		userId: a.userId ?? null,
		date: dayToDate(a.date),
		type: word(AbsenceType, a.type) ?? 'other',
		halfDay: a.halfDay,
		note: a.note,
		kind: word<'closure'>(AbsenceKind, a.kind) ?? undefined
	};
}

const HINTS: Record<PbDayHint, DayHint | null> = {
	[PbDayHint.UNSPECIFIED]: null,
	[PbDayHint.BREAK]: 'break',
	[PbDayHint.CONTINUOUS]: 'continuous',
	[PbDayHint.OPEN_TIMER]: 'openTimer',
	[PbDayHint.PROJECTS_OVER_PRESENCE]: 'projectsOverPresence'
};

function toDay(d: PbDay): AttendanceDay {
	return {
		date: dayToDate(d.date),
		records: d.records.map(toRecord),
		absence: d.absence ? toAbsence(d.absence) : null,
		isWorkDay: d.isWorkDay,
		isEmployed: d.isEmployed,
		targetSec: d.targetSec,
		creditSec: d.creditSec,
		actualSec: d.actualSec,
		saldoSec: d.saldoSec,
		mode: word(PbRecordingMode, d.mode) ?? 'entries',
		modeSource: word(PbModeSource, d.modeSource) ?? 'default',
		modelName: d.modelName ?? null,
		presenceSec: d.presenceSec,
		entriesSec: d.entriesSec,
		blocks: d.blocks.map((b) => [ms(b.start), ms(b.end)]),
		firstStart: msOrNull(d.firstStart),
		lastEnd: msOrNull(d.lastEnd),
		breakSec: d.breakSec,
		hints: d.hints.flatMap((hint) => HINTS[hint] ?? [])
	};
}

export interface TodayAttendance {
	/** The day so far, the running timer and the open session included; `null` without an organisation. */
	day: AttendanceDay | null;
	/** Today's session without an end. */
	openRecord: AttendanceRecord | null;
	/** Yesterday's session without an end that nobody has settled. */
	unresolvedPrev: AttendanceRecord | null;
	todayAbsence: WorkAbsence | null;
	/** When this was the state, by the clock here: what runs has gone on since. */
	loadedAt: number;
}

export interface Today {
	/** The one clock of the header and the source of the day (specs/012 R7). */
	recording: { mode: RecordingMode; source: ModeSource; modelName: string | null };
	attendance: TodayAttendance;
}

export async function loadToday(): Promise<Today> {
	const res = await attendance.today({});
	const day = res.day ? toDay(res.day) : null;
	return {
		recording: {
			mode: day?.mode ?? 'entries',
			source: day?.modeSource ?? 'default',
			modelName: day?.modelName ?? null
		},
		attendance: {
			day,
			openRecord: res.openRecord ? toRecord(res.openRecord) : null,
			unresolvedPrev: res.unresolvedPrev ? toRecord(res.unresolvedPrev) : null,
			todayAbsence: day?.absence ?? null,
			loadedAt: Date.now()
		}
	};
}

/** The days on which something happened or should have; without `userId` the own ones. */
export async function loadHistory(from: Date, to: Date, userId?: string): Promise<AttendanceDay[]> {
	const res = await attendance.history({ from: instant(from), to: instant(to), userId });
	return res.days.map(toDay);
}

/** Every day of a month (1 to 12); without `userId` the own ones. */
export async function loadMonth(
	year: number,
	month: number,
	userId?: string
): Promise<AttendanceDay[]> {
	return (await attendance.calendarMonth({ year, month, userId })).days.map(toDay);
}

export type SessionType = AttendanceRecord['type'];

export async function clockIn(type: SessionType): Promise<void> {
	await attendance.clockIn({ type: valueOf(RecordType, type) });
}

/** Ends the session; a running task is booked at the same instant: whether there was one. */
export async function clockOut(id: string): Promise<boolean> {
	return (await attendance.clockOut({ id })).entries.length > 0;
}

/** How a session of an earlier day without an end is settled. */
export type Resolution =
	| { action: 'correct'; clockedOut: number }
	| { action: 'business_trip' }
	/** The session does not count. */
	| { action: 'ignore' };

export async function resolveRecord(id: string, how: Resolution): Promise<void> {
	await attendance.resolveUnresolved({
		id,
		action: valueOf(ResolveAction, how.action),
		clockedOut: how.action === 'correct' ? instant(how.clockedOut) : undefined
	});
}

/** An end or a start that is absent stays as it is. */
export async function correctRecord(
	id: string,
	record: { clockedIn?: number; clockedOut?: number; type: SessionType; note: string }
): Promise<void> {
	await attendance.correctRecord({
		id,
		clockedIn: record.clockedIn === undefined ? undefined : instant(record.clockedIn),
		clockedOut: record.clockedOut === undefined ? undefined : instant(record.clockedOut),
		type: valueOf(RecordType, record.type),
		note: record.note
	});
}

export async function deleteRecord(id: string): Promise<void> {
	await attendance.deleteRecord({ id });
}

export interface AbsenceInput {
	/** YYYY-MM-DD */
	date: string;
	/** Vacation becomes a leave of one day. */
	type: Exclude<WorkAbsence['type'], 'holiday'>;
	halfDay?: boolean;
	note?: string;
}

/** A single day of the own; returns its id. */
export async function addAbsence(absence: AbsenceInput): Promise<string> {
	const type = valueOf(AbsenceType, absence.type);
	return (await attendance.addAbsence({ ...absence, type })).id;
}

/** Removes the day, or withdraws the leave with this id. */
export async function deleteAbsence(id: string): Promise<void> {
	await attendance.deleteAbsence({ id });
}
