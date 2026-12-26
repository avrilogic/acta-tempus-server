/**
 * Arrow and page keys of the own date and time fields (specs/011, plan D3).
 * Pure, relative imports only.
 */

import { addDays, daysInMonth, keyOf } from '../leave/dates.js';
import { dayParts, isTimeValue, minutesOf, timeFromMinutes, timeOf } from './format.js';

export type DayBounds = { min?: string | null; max?: string | null };

/** A day inside `min`/`max` (keys compare as strings). */
export function clampDay(key: string, bounds: DayBounds = {}): string {
	if (bounds.min && key < bounds.min) return bounds.min;
	if (bounds.max && key > bounds.max) return bounds.max;
	return key;
}

/** `-1`, `0`, `1` like `localeCompare`, for two day keys. */
export function compareDay(a: string, b: string): number {
	return a < b ? -1 : a > b ? 1 : 0;
}

/** Arrow up / down: one day later or earlier; an empty field starts at today. */
export function stepDay(key: string, days: number, opts: DayBounds & { today: string }): string {
	if (!dayParts(key)) return clampDay(opts.today, opts);
	return clampDay(addDays(key, days), opts);
}

/** Page up / down: the same day of another month, clamped to its length. */
export function stepMonth(
	key: string,
	months: number,
	opts: DayBounds & { today: string }
): string {
	const parts = dayParts(key);
	if (!parts) return clampDay(opts.today, opts);
	const [y, m, d] = parts;
	const index = y * 12 + (m - 1) + months;
	const year = Math.floor(index / 12);
	const month = (index % 12) + 1;
	return clampDay(keyOf(year, month, Math.min(d, daysInMonth(year, month))), opts);
}

/**
 * Arrow up / down on a time: to the next or previous multiple of `step`
 * minutes (`08:07` ↑ 15 → `08:15`), wrapping at midnight like the browser's
 * field. `step` 1 is the plain minute (Shift), 60 the hour (Page keys) —
 * those move by the amount without snapping. An empty field starts at now.
 */
export function stepTime(
	value: string,
	direction: 1 | -1,
	opts: { step: number; snap: boolean; now: Date }
): string {
	const base = minutesOf(isTimeValue(value) ? value : timeOf(opts.now));
	if (!opts.snap || opts.step <= 1) return timeFromMinutes(base + direction * opts.step);
	const s = opts.step;
	const next = direction > 0 ? Math.floor(base / s) * s + s : Math.ceil(base / s) * s - s;
	return timeFromMinutes(next);
}

/** A time inside `min`/`max` (`HH:MM` compares as a string). */
export function timeInRange(value: string, min?: string | null, max?: string | null): boolean {
	if (min && value < min) return false;
	if (max && value > max) return false;
	return true;
}
