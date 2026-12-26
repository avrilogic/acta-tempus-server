/**
 * Display of the own date and time fields (specs/011): calendar days as
 * `YYYY-MM-DD` keys, times as `HH:MM`, shown in the app language's order.
 * Relative imports only: Playwright loads this module without SvelteKit
 * (`e2e/date-input-rules.spec.ts`).
 */

import { daysInMonth, keyOf } from '../leave/dates.js';

/** The parts of a numeric date in the order a language writes them. */
export type DatePart = 'day' | 'month' | 'year';

const pad = (n: number) => String(n).padStart(2, '0');

const orders = new Map<string, DatePart[]>();

/**
 * Order of day, month and year as the app shows dates in lists
 * (`i18n.formatDate`): German day.month.year, English month/day/year.
 * Taken from `Intl`, so a field reads what it writes.
 */
export function dateOrder(locale: string): DatePart[] {
	let order = orders.get(locale);
	if (!order) {
		order = new Intl.DateTimeFormat(locale, { day: '2-digit', month: '2-digit', year: 'numeric' })
			.formatToParts(new Date(2026, 10, 19))
			.map((p) => p.type)
			.filter((t): t is DatePart => t === 'day' || t === 'month' || t === 'year');
		orders.set(locale, order);
	}
	return order;
}

/** Splits a valid key into numbers; null for anything else. */
export function dayParts(key: string): [number, number, number] | null {
	const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(key);
	if (!m) return null;
	const [y, mo, d] = [Number(m[1]), Number(m[2]), Number(m[3])];
	if (mo < 1 || mo > 12 || d < 1 || d > daysInMonth(y, mo)) return null;
	return [y, mo, d];
}

/** A real calendar day as `YYYY-MM-DD` (no 31 February). */
export function isDayKey(value: string): boolean {
	return dayParts(value) !== null;
}

/** A time of day as `HH:MM`, 00:00–23:59. */
export function isTimeValue(value: string): boolean {
	const m = /^(\d{2}):(\d{2})$/.exec(value);
	return !!m && Number(m[1]) <= 23 && Number(m[2]) <= 59;
}

/** Local midnight of a key, for `Intl` (which formats instants). */
function localDate(key: string): Date | null {
	const p = dayParts(key);
	return p ? new Date(p[0], p[1] - 1, p[2]) : null;
}

/** `2026-11-19` → `19.11.2026` (de) / `11/19/2026` (en); '' for no day. */
export function formatDateField(key: string, locale: string): string {
	const d = localDate(key);
	if (!d) return '';
	return new Intl.DateTimeFormat(locale, {
		day: '2-digit',
		month: '2-digit',
		year: 'numeric'
	}).format(d);
}

/** Short weekday of a key: `Do` / `Thu`; '' for no day. */
export function weekdayShort(key: string, locale: string): string {
	const d = localDate(key);
	if (!d) return '';
	return new Intl.DateTimeFormat(locale, { weekday: 'short' }).format(d).replace('.', '');
}

/** `Donnerstag, 19. November 2026`, for screen readers and titles. */
export function formatDateLong(key: string, locale: string): string {
	const d = localDate(key);
	if (!d) return '';
	return new Intl.DateTimeFormat(locale, {
		weekday: 'long',
		day: 'numeric',
		month: 'long',
		year: 'numeric'
	}).format(d);
}

/** `08:30` stays `08:30`; anything that is no time becomes ''. */
export function formatTimeField(value: string): string {
	return isTimeValue(value) ? value : '';
}

/** The local calendar day of an instant (the browser's "today"). */
export function dayKeyOf(date: Date): string {
	return keyOf(date.getFullYear(), date.getMonth() + 1, date.getDate());
}

/** `HH:MM` of an instant, local time. */
export function timeOf(date: Date): string {
	return `${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

/** Minutes since midnight of `HH:MM`. */
export function minutesOf(value: string): number {
	const [h, m] = value.split(':').map(Number);
	return h * 60 + m;
}

/** `HH:MM` of minutes since midnight, wrapped into one day. */
export function timeFromMinutes(minutes: number): string {
	const m = ((minutes % 1440) + 1440) % 1440;
	return `${pad(Math.floor(m / 60))}:${pad(m % 60)}`;
}
