import type { DayKey } from './dates.js';

/** A special day of the organisation or of one person (specs/010 D7). */
export interface SpecialDayLike {
	id: string;
	/** null = everyone in the organisation. */
	userId: string | null;
	kind: 'holiday' | 'closure';
	halfDay: boolean;
	dateFrom: DayKey;
	dateTo: DayKey;
	/** The single date repeats every year from its own year on. */
	yearly: boolean;
	note: string;
}

export interface DayHoliday {
	half: boolean;
	name: string;
	source: 'imported' | 'organization' | 'person';
}

/** What falls on a day. */
export interface DayInput {
	employed: boolean;
	workDay: boolean;
	holiday: DayHoliday | null;
	closure: { half: boolean; note: string } | null;
	absence: { type: 'sick' | 'other'; half: boolean; note: string } | null;
	leave: { id: string; half: boolean; status: 'requested' | 'approved' } | null;
}

/** Shares of a working day: 0, ½ or 1. */
export interface DayCost {
	/** What is to be worked, were nobody away: less on a holiday. */
	capacity: number;
	/** Share taken by sickness or another absence. */
	absence: number;
	closure: number;
	leave: number;
}

/**
 * What one calendar day costs a person (specs/010 D3). The leave dialog, the
 * balance and the calendar all show the backend's count.
 */
export interface CostedDay {
	key: DayKey;
	input: DayInput;
	cost: DayCost;
}
