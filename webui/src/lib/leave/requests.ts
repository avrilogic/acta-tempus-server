import type { DayKey } from './dates.js';
import type { DayHoliday } from './days.js';

export interface LeaveRange {
	from: DayKey;
	to: DayKey;
	/** The first day is a half one. */
	halfStart: boolean;
	halfEnd: boolean;
}

export interface LeaveRow extends LeaveRange {
	id: string;
	status: 'requested' | 'approved' | 'declined' | 'withdrawn';
	note: string;
	/** Reason of a decline. */
	decisionNote: string;
	/** Raised by every write; a change names the one it saw. */
	version: number;
}

/** A request somebody waits for an answer to. */
export interface PendingLeave extends LeaveRow {
	/** Who asks. */
	name: string;
	/** What it costs. */
	days: number;
}

/** Why a day of the range costs what it costs (dialog list, FR-009). */
export type PreviewReason =
	'leave' | 'notEmployed' | 'nonWorkDay' | 'holiday' | 'sick' | 'other' | 'closure' | 'overlap';

export interface PreviewDay {
	key: DayKey;
	/** What this leave takes on the day: 0, ½ or 1. */
	cost: number;
	reason: PreviewReason;
	/** The leave itself is half on this day (first or last day). */
	halfLeave: boolean;
	holiday: DayHoliday | null;
	closure: { note: string; half: boolean } | null;
}

export interface LeavePreview {
	days: PreviewDay[];
	total: number;
	years: { year: number; hasAccount: boolean; availableAfter: number }[];
	overlaps: { from: DayKey; to: DayKey }[];
	/** Members change only days from today on (FR-018). */
	pastLocked: boolean;
	/** Saving makes a request the admins decide (D8). */
	needsApproval: boolean;
	/** Colleagues on leave on days of the range (US5 scenario 6). */
	colleagues: { name: string; from: DayKey; to: DayKey }[];
}

/** `away`: sick or other, for who may not see the reason. */
export type TeamDayKind = 'leave' | 'requested' | 'sick' | 'other' | 'away' | 'closure';

export interface TeamDay {
	kind: TeamDayKind;
	half: boolean;
	leaveId: string | null;
}

/** Who of the team is away on which day (specs/010 US5, FR-017). */
export interface TeamMonth {
	header: {
		key: DayKey;
		/** The name of the holiday. */
		holiday: string | null;
		/** The note of the closure. */
		closure: string | null;
		/** How many are away; a request does not count. */
		away: number;
	}[];
	members: {
		id: string;
		name: string;
		color: string;
		/** By day, only those with something on it. */
		days: Record<DayKey, TeamDay>;
	}[];
	leaves: LeaveRow[];
	/** The caller decides requests. */
	approver: boolean;
}

/** What one employment granted and paid out in a year (§ 6 (2) BUrlG). */
export interface LeaveCertificate {
	year: number;
	person: string;
	organization: string;
	/** `null`: not employed in that year. */
	employment: {
		start: DayKey;
		employer: string;
		/** Days of the year within the employment. */
		from: DayKey;
		to: DayKey;
		owed: number;
		granted: number;
		paidOut: number;
	} | null;
	/** All of the year, to choose from. */
	employments: { start: DayKey; end: DayKey | null; employer: string }[];
}
