import type { DayKey } from './dates.js';

/** One row of the contract timeline. */
export interface ContractPeriod {
	/** First day the row applies. */
	validFrom: DayKey;
	/** 0 = left the organisation. */
	weeklyHours: number;
	/** Employer's name (personal organisations); '' in team organisations. */
	employer: string;
}

export type TwelfthsReason = 'joinedSecondHalf' | 'leftBeforeWaiting' | 'leftFirstHalf';

/** What one employment brings in a year by the Bundesurlaubsgesetz (specs/010 D4). */
export interface EmploymentEntitlement {
	start: DayKey;
	/** Last day; null = still employed. */
	end: DayKey | null;
	employer: string;
	hasAccount: boolean;
	rule: 'full' | 'twelfths';
	reason: TwelfthsReason | null;
	/** Full months of employment in the year for twelfths, 12 for the full year. */
	months: number;
	/** Leave days per year valid within the year, by period. */
	rates: { from: DayKey; to: DayKey; days: number }[];
	/** Before rounding. */
	raw: number;
	/** § 5 (2): a fraction of at least one half was rounded up. */
	roundedUp: boolean;
	days: number;
	/** Deducted under § 6 (at most `days`). */
	previousEmployer: number;
	/** What this employment owes in the year. */
	owed: number;
}

const sameEmployer = (a: string, b: string) => a.trim().toLowerCase() === b.trim().toLowerCase();

/**
 * Statutory minimum for a full year (§ 3 BUrlG): 24 working days on a six-day
 * week, scaled to the working days per week (FR-006).
 */
export function statutoryMinimum(workDaysPerWeek: number): number {
	return (24 * workDaysPerWeek) / 6;
}

/**
 * Whether a new contract row starts an employment inside a year, so leave
 * granted by previous employers in that year may count against it (§ 6,
 * FR-019/FR-020): it has hours, does not start on 1 January, and is the first
 * row, follows an exit (0 hours) or names another employer than the row before.
 */
export function startsEmploymentMidYear(contracts: ContractPeriod[], row: ContractPeriod): boolean {
	if (row.weeklyHours <= 0 || row.validFrom.slice(5) === '01-01') return false;
	const before = [...contracts]
		.filter((c) => c.validFrom < row.validFrom)
		.sort((a, b) => a.validFrom.localeCompare(b.validFrom))
		.pop();
	if (!before || before.weeklyHours === 0) return true;
	return !sameEmployer(before.employer, row.employer);
}
