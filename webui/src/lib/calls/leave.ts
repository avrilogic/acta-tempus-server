import { leave, worktime, worktimeSpecialDays } from '#lib/api.js';
import {
	AbsenceType,
	AdjustmentKind as PbAdjustmentKind,
	EntitlementRule,
	HolidaySource,
	LeaveStatus,
	PreviewReason,
	TeamDayKind as PbTeamDayKind,
	TwelfthsReason,
	type Adjustment as PbAdjustment,
	type CostedDay as PbCostedDay,
	type DayHoliday as PbDayHoliday,
	type EmploymentEntitlement as PbEmploymentEntitlement,
	type Leave as PbLeave,
	type PendingLeave as PbPendingLeave,
	type PreviewDay as PbPreviewDay,
	type YearBalance as PbYearBalance
} from '#lib/gen/acta/leave/v1/leave_pb.js';
import { SpecialDayKind } from '#lib/gen/acta/worktime/v1/worktime_pb.js';
import type { Adjustment, AdjustmentKind, YearBalance } from '#lib/leave/balance.js';
import type { CostedDay, DayHoliday, SpecialDayLike } from '#lib/leave/days.js';
import type { EmploymentEntitlement } from '#lib/leave/entitlement.js';
import type {
	LeaveCertificate,
	LeavePreview,
	LeaveRange,
	LeaveRow,
	PendingLeave,
	PreviewDay,
	TeamDayKind,
	TeamMonth
} from '#lib/leave/requests.js';
import { valueOf, word } from './wire.js';

/** The app writes these words together: `NOT_EMPLOYED` → `notEmployed`. */
function camelWord<T extends string>(type: Parameters<typeof word>[0], value: number): T | null {
	const joined = word(type, value)?.replace(/_(.)/g, (_, c: string) => c.toUpperCase());
	return (joined as T | undefined) ?? null;
}

const toHoliday = (h: PbDayHoliday | undefined): DayHoliday | null =>
	h ? { half: h.half, name: h.name, source: word(HolidaySource, h.source) ?? 'imported' } : null;

function toCostedDay({ key, input, cost }: PbCostedDay): CostedDay {
	return {
		key,
		input: {
			employed: input?.employed ?? false,
			workDay: input?.workDay ?? false,
			holiday: toHoliday(input?.holiday),
			closure: input?.closure ? { half: input.closure.half, note: input.closure.note } : null,
			absence: input?.absence
				? {
						type: word(AbsenceType, input.absence.type) ?? 'other',
						half: input.absence.half,
						note: input.absence.note
					}
				: null,
			leave: input?.leave
				? {
						id: input.leave.id,
						half: input.leave.half,
						status: word(LeaveStatus, input.leave.status) ?? 'approved'
					}
				: null
		},
		cost: {
			capacity: cost?.capacity ?? 0,
			absence: cost?.absence ?? 0,
			closure: cost?.closure ?? 0,
			leave: cost?.leave ?? 0
		}
	};
}

const toLeave = (l: PbLeave | PbPendingLeave): LeaveRow => ({
	id: l.id,
	from: l.from,
	to: l.to,
	halfStart: l.halfStart,
	halfEnd: l.halfEnd,
	status: word(LeaveStatus, l.status) ?? 'approved',
	note: l.note,
	decisionNote: l.decisionNote,
	version: l.version
});

const toPreviewDay = (d: PbPreviewDay): PreviewDay => ({
	key: d.key,
	cost: d.cost,
	reason: camelWord(PreviewReason, d.reason) ?? 'leave',
	halfLeave: d.halfLeave,
	holiday: toHoliday(d.holiday),
	closure: d.closure ? { note: d.closure.note, half: d.closure.half } : null
});

/** What each day of a range costs; at most 400 days. */
export async function leaveDays(from: string, to: string): Promise<CostedDay[]> {
	return (await leave.days({ from, to })).days.map(toCostedDay);
}

/** The own leave that touches a range, by start; withdrawn leave never. */
export async function listLeaves(
	from: string,
	to: string,
	includeDeclined = false
): Promise<LeaveRow[]> {
	return (await leave.list({ from, to, includeDeclined })).leaves.map(toLeave);
}

/** What a range would cost and leave over; `id`: the leave that is being changed. */
export async function previewLeave(range: LeaveRange, id?: string): Promise<LeavePreview> {
	const res = await leave.preview({ ...range, id });
	return {
		days: res.days.map(toPreviewDay),
		total: res.total,
		years: res.years.map((y) => ({
			year: y.year,
			hasAccount: y.hasAccount,
			availableAfter: y.availableAfter
		})),
		overlaps: res.overlaps.map(({ from, to }) => ({ from, to })),
		pastLocked: res.pastLocked,
		needsApproval: res.needsApproval,
		colleagues: res.colleagues.map(({ name, from, to }) => ({ name, from, to }))
	};
}

/** A leave and the version a change starts from. */
type Stored = Pick<LeaveRow, 'id' | 'version'>;

/** Records leave, or a request when the organisation wants to approve it. */
export async function createLeave(
	range: LeaveRange & { note?: string }
): Promise<Pick<LeaveRow, 'id' | 'version' | 'status'>> {
	const { id, version, status } = await leave.create(range);
	return { id, version, status: word(LeaveStatus, status) ?? 'approved' };
}

export async function updateLeave(
	{ id, version }: Stored,
	range: LeaveRange & { note?: string }
): Promise<void> {
	await leave.update({ ...range, id, version });
}

export async function withdrawLeave({ id, version }: Stored): Promise<void> {
	await leave.withdraw({ id, version });
}

/** One day of a leave half or whole again; a day inside the range splits it. */
export async function setHalfDay(
	{ id, version }: Stored,
	day: string,
	half: boolean
): Promise<void> {
	await leave.halfDay({ id, version, day, half });
}

/** Approves or declines a request; the note is the reason of a decline. */
export async function decideLeave(
	{ id, version }: Stored,
	approve: boolean,
	note = ''
): Promise<void> {
	await leave.decide({ id, version, approve, note });
}

/** The requests the caller can decide, by start; none for who decides none. */
export async function pendingLeaves(): Promise<PendingLeave[]> {
	return (await leave.pending({})).requests.map((r) => ({
		...toLeave(r),
		name: r.name,
		days: r.days
	}));
}

/** Who is away on which day; at most 62 days. */
export async function teamLeave(from: string, to: string): Promise<TeamMonth> {
	const res = await leave.team({ from, to });
	return {
		header: res.header.map((h) => ({
			key: h.key,
			holiday: h.holiday?.name ?? null,
			closure: h.closure?.note ?? null,
			away: h.away
		})),
		members: res.members.map((m) => ({
			id: m.id,
			name: m.name,
			color: m.color,
			days: Object.fromEntries(
				Object.entries(m.days).map(([key, d]) => [
					key,
					{
						kind: word<TeamDayKind>(PbTeamDayKind, d.kind) ?? 'away',
						half: d.half,
						leaveId: d.leaveId ?? null
					}
				])
			)
		})),
		leaves: res.leaves.map(toLeave),
		approver: res.approver
	};
}

const toAdjustment = (a: PbAdjustment): Adjustment => ({
	id: a.id,
	kind: word(PbAdjustmentKind, a.kind) ?? 'correction',
	days: a.days,
	note: a.note,
	date: a.date ?? null
});

const toEmployment = (e: PbEmploymentEntitlement): EmploymentEntitlement => ({
	start: e.start,
	end: e.end ?? null,
	employer: e.employer,
	hasAccount: e.hasAccount,
	rule: word(EntitlementRule, e.rule) ?? 'full',
	reason: camelWord(TwelfthsReason, e.reason),
	months: e.months,
	rates: e.rates.map(({ from, to, days }) => ({ from, to, days })),
	raw: e.raw,
	roundedUp: e.roundedUp,
	days: e.days,
	previousEmployer: e.previousEmployer,
	owed: e.owed
});

const toBalance = (b: PbYearBalance): YearBalance => ({
	year: b.year,
	hasAccount: b.hasAccount,
	entitlement: {
		total: b.entitlement?.total ?? 0,
		employments: b.entitlement?.employments.map(toEmployment) ?? []
	},
	override: b.override ? { days: b.override.days, note: b.override.note } : null,
	entitlementDays: b.entitlementDays,
	carryIn: b.carryIn,
	carryInManual: b.carryInManual,
	carryUntil: b.carryUntil ?? null,
	carryUsed: b.carryUsed,
	carryLeft: b.carryLeft,
	carryExpired: b.carryExpired,
	adjustments: b.adjustments.map(toAdjustment),
	adjustmentsTotal: b.adjustmentsTotal,
	taken: b.taken,
	planned: b.planned,
	requested: b.requested,
	closureDays: b.closureDays,
	available: b.available
});

/** The leave account of a year, the caller's own without `userId`. */
export async function leaveBalance(year: number, userId?: string): Promise<YearBalance> {
	return toBalance((await leave.balance({ year, userId })).balance!);
}

/** Sets by hand what is otherwise computed for a year; absent fields stay. */
export async function setLeaveYear(
	userId: string,
	year: number,
	set: {
		/** `null`: back to the computed entitlement. */
		overrideDays?: number | null;
		overrideNote?: string;
		/** `null`: back to the computed rest of the year before. */
		carryIn?: number | null;
		/** Empty: the organisation's. */
		carryoverUntil?: string;
	}
): Promise<void> {
	await leave.setYear({
		...set,
		userId,
		year,
		overrideDays: set.overrideDays ?? undefined,
		clearOverrideDays: set.overrideDays === null,
		carryIn: set.carryIn ?? undefined,
		clearCarryIn: set.carryIn === null
	});
}

export async function addAdjustment(
	userId: string,
	year: number,
	booking: { kind: AdjustmentKind; days: number; date?: string; note?: string }
): Promise<void> {
	await leave.addAdjustment({
		...booking,
		userId,
		year,
		kind: valueOf(PbAdjustmentKind, booking.kind)
	});
}

export async function deleteAdjustment(id: string): Promise<void> {
	await leave.deleteAdjustment({ id });
}

/** What a new employment has to deduct (§ 6 BUrlG), from this organisation's records. */
export async function proposePreviousEmployer(
	validFrom: string,
	userId?: string
): Promise<{ year: number; proposed: number; recorded: number | null; employers: string[] }> {
	const res = await leave.previousEmployer({ validFrom, userId });
	return {
		year: res.year,
		proposed: res.proposed,
		recorded: res.recorded ?? null,
		employers: res.employments.map((e) => e.employer).filter(Boolean)
	};
}

/** Replaces the deduction of the employment that starts on `validFrom`; 0 removes it. */
export async function setPreviousEmployer(
	validFrom: string,
	days: number,
	userId?: string
): Promise<void> {
	await leave.setPreviousEmployer({ validFrom, days, userId });
}

/** What one employment granted and paid out in a year; without `start` the last one. */
export async function leaveCertificate(
	year: number,
	of: { userId?: string; start?: string } = {}
): Promise<LeaveCertificate> {
	const res = await leave.certificate({ year, ...of });
	const e = res.employment;
	return {
		year: res.year,
		person: res.person,
		organization: res.organization,
		employment: e
			? {
					start: e.start,
					employer: e.employer,
					from: e.from,
					to: e.to,
					owed: e.owed,
					granted: e.granted,
					paidOut: e.paidOut
				}
			: null,
		employments: res.employments.map((e) => ({
			start: e.start,
			end: e.end ?? null,
			employer: e.employer
		}))
	};
}

export interface LeaveSettings {
	leaveApproval: boolean;
	/** `MM-DD`; empty: no deadline. */
	leaveCarryoverUntil: string;
	/** Proposed for new contracts. */
	defaultLeaveDays: number | null;
}

/** Changes what is given; `defaultLeaveDays: null` proposes nothing any more. */
export async function updateLeaveSettings(set: Partial<LeaveSettings>): Promise<void> {
	await worktime.updateLeaveSettings({
		...set,
		defaultLeaveDays: set.defaultLeaveDays ?? undefined,
		clearDefaultLeaveDays: set.defaultLeaveDays === null
	});
}

/** A holiday or a closure of the organisation or of one person. */
export async function addSpecialDay(
	day: Omit<SpecialDayLike, 'id' | 'dateTo'> & { dateTo?: string }
): Promise<void> {
	await worktimeSpecialDays.add({
		...day,
		kind: valueOf(SpecialDayKind, day.kind),
		userId: day.userId ?? undefined
	});
}

export async function deleteSpecialDay(id: string): Promise<void> {
	await worktimeSpecialDays.delete({ id });
}
