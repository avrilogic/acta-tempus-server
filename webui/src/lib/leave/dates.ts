/**
 * Calendar days as `YYYY-MM-DD` keys. Arithmetic in UTC, so the result does
 * not depend on the process time zone or on summer time. Relative imports
 * only: Playwright loads the leave modules without SvelteKit (specs/010 D14).
 */

export type DayKey = string;

function parts(key: DayKey): [number, number, number] {
	const [y, m, d] = key.split('-').map(Number);
	return [y, m, d];
}

function toKey(date: Date): DayKey {
	const y = date.getUTCFullYear();
	const m = String(date.getUTCMonth() + 1).padStart(2, '0');
	const d = String(date.getUTCDate()).padStart(2, '0');
	return `${y}-${m}-${d}`;
}

function utc(key: DayKey): Date {
	const [y, m, d] = parts(key);
	return new Date(Date.UTC(y, m - 1, d));
}

export function addDays(key: DayKey, days: number): DayKey {
	const date = utc(key);
	date.setUTCDate(date.getUTCDate() + days);
	return toKey(date);
}

/** ISO weekday: 1 = Monday … 7 = Sunday. */
export function isoWeekday(key: DayKey): number {
	const day = utc(key).getUTCDay();
	return day === 0 ? 7 : day;
}

export function daysInMonth(year: number, month: number): number {
	return new Date(Date.UTC(year, month, 0)).getUTCDate();
}

export function keyOf(year: number, month: number, day: number): DayKey {
	return `${year}-${String(month).padStart(2, '0')}-${String(day).padStart(2, '0')}`;
}

/** Number of days from `from` to `to`, both included. */
export function daysBetween(from: DayKey, to: DayKey): number {
	return Math.round((utc(to).getTime() - utc(from).getTime()) / 86_400_000) + 1;
}
