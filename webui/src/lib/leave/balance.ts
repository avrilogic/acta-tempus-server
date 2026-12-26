import type { DayKey } from './dates.js';
import type { EmploymentEntitlement } from './entitlement.js';

export type AdjustmentKind = 'previous_employer' | 'payout' | 'correction' | 'forfeiture';

export interface Adjustment {
	id: string;
	kind: AdjustmentKind;
	/**
	 * Signed change of the available days; for `previous_employer` the days
	 * granted or paid out by previous employers (positive), deducted from the
	 * entitlement (§ 6 BUrlG).
	 */
	days: number;
	note: string;
	date: DayKey | null;
}

/**
 * The leave account of a year as a ledger (specs/010 D5): entitlement (or what
 * was set by hand) + carry-over + adjustments − leave. The backend computes it.
 */
export interface YearBalance {
	year: number;
	/** No leave days on any contract and none set by hand: no balance to show. */
	hasAccount: boolean;
	/** As computed from the contracts. */
	entitlement: { total: number; employments: EmploymentEntitlement[] };
	/** Set by hand instead of the computed entitlement. */
	override: { days: number; note: string } | null;
	/** Override or computed entitlement after § 6. */
	entitlementDays: number;
	carryIn: number;
	carryInManual: boolean;
	/** Deadline of the carry-over; null = none. */
	carryUntil: DayKey | null;
	/** Leave up to the deadline that used the carry-over. */
	carryUsed: number;
	/** Carry-over not used by the deadline (or so far). */
	carryLeft: number;
	/** The deadline passed with a rest: marked, never removed (spec Q2). */
	carryExpired: boolean;
	adjustments: Adjustment[];
	/** Sum of the adjustments except `previous_employer` (inside the entitlement). */
	adjustmentsTotal: number;
	/** Approved leave and closure days up to today. */
	taken: number;
	/** Approved leave and closure days after today. */
	planned: number;
	/** Requests not decided yet. */
	requested: number;
	/** Part of taken + planned from closures. */
	closureDays: number;
	available: number;
}
