/**
 * What the own date and time fields read (specs/011, plan D2). Pure and
 * relative imports only, tested without a browser in
 * `e2e/date-input-rules.spec.ts`.
 *
 * Both languages' words are read whatever the UI language is: a German user
 * who types `today` means today too.
 */

import { addDays, daysInMonth, isoWeekday, keyOf } from '../leave/dates.js';
import { dateOrder, dayKeyOf, timeOf, type DatePart } from './format.js';

/** Years a typed date may have; anything else is a typo (`0226`). */
export const YEAR_MIN = 1900;
export const YEAR_MAX = 2199;

/** Words for a day relative to today. */
const RELATIVE_WORDS: Record<string, number> = {
	heute: 0,
	today: 0,
	jetzt: 0,
	now: 0,
	morgen: 1,
	tomorrow: 1,
	gestern: -1,
	yesterday: -1,
	übermorgen: 2,
	uebermorgen: 2,
	vorgestern: -2
};

/** Weekday names by ISO weekday (1 = Monday), both languages. */
const WEEKDAY_NAMES: [number, string][] = [
	[1, 'montag'],
	[2, 'dienstag'],
	[3, 'mittwoch'],
	[4, 'donnerstag'],
	[5, 'freitag'],
	[6, 'samstag'],
	[7, 'sonntag'],
	[1, 'monday'],
	[2, 'tuesday'],
	[3, 'wednesday'],
	[4, 'thursday'],
	[5, 'friday'],
	[6, 'saturday'],
	[7, 'sunday']
];

export type DateContext = {
	/** App language: decides the order of day and month. */
	locale: string;
	/** The browser's local day (`YYYY-MM-DD`). */
	today: string;
};

function validDay(year: number, month: number, day: number): string | null {
	if (!Number.isInteger(year) || year < YEAR_MIN || year > YEAR_MAX) return null;
	if (month < 1 || month > 12) return null;
	if (day < 1 || day > daysInMonth(year, month)) return null;
	return keyOf(year, month, day);
}

/** A two-digit year in the hundred years around today (−50 … +49). */
function fullYear(digits: string, todayYear: number): number {
	if (digits.length !== 2) return Number(digits);
	const yy = Number(digits);
	const low = todayYear - 50;
	const candidate = Math.floor(low / 100) * 100 + yy;
	return candidate < low ? candidate + 100 : candidate;
}

function weekdayOf(word: string, today: string): string | null {
	const name = word.replace(/\.$/, '');
	if (name.length < 2 || !/^[a-zäöü]+$/.test(name)) return null;
	const days = new Set(WEEKDAY_NAMES.filter(([, n]) => n.startsWith(name)).map(([d]) => d));
	if (days.size !== 1) return null;
	const [day] = days;
	return addDays(today, day - isoWeekday(today));
}

/** Day and month (and year) from numeric parts in the language's order. */
function fromParts(parts: string[], order: DatePart[], ctx: DateContext): string | null {
	const [ty, tm] = ctx.today.split('-').map(Number);
	if (parts.length < 3 && parts.some((p) => p.length > 2)) return null;
	if (parts.length === 1) return validDay(ty, tm, Number(parts[0]));
	if (parts.length === 2) {
		const dm = order.filter((p) => p !== 'year');
		const v: Record<string, number> = {};
		dm.forEach((p, i) => (v[p] = Number(parts[i])));
		return validDay(ty, v.month, v.day);
	}
	// A leading four-digit year is ISO order, whatever the language.
	const effective: DatePart[] = parts[0].length === 4 ? ['year', 'month', 'day'] : order;
	const v: Record<string, string> = {};
	effective.forEach((p, i) => (v[p] = parts[i]));
	if (v.year.length !== 2 && v.year.length !== 4) return null;
	if (v.day.length > 2 || v.month.length > 2) return null;
	return validDay(fullYear(v.year, ty), Number(v.month), Number(v.day));
}

/** Digits only: 1–2 day, 3 `D MM`, 4 `DD MM`, 6 `DD MM YY`, 8 `DD MM YYYY` (or `YYYYMMDD`). */
function fromDigits(digits: string, order: DatePart[], ctx: DateContext): string | null {
	const n = digits.length;
	if (n <= 2) return fromParts([digits], order, ctx);
	if (n === 3) return fromParts([digits.slice(0, 1), digits.slice(1)], order, ctx);
	if (n === 4) return fromParts([digits.slice(0, 2), digits.slice(2)], order, ctx);
	if (n === 6)
		return fromParts([digits.slice(0, 2), digits.slice(2, 4), digits.slice(4)], order, ctx);
	if (n === 8) {
		const local = fromParts(
			[digits.slice(0, 2), digits.slice(2, 4), digits.slice(4)],
			[...order.filter((p) => p !== 'year'), 'year' as DatePart],
			ctx
		);
		return (
			local ?? fromParts([digits.slice(0, 4), digits.slice(4, 6), digits.slice(6)], order, ctx)
		);
	}
	return null;
}

/**
 * Reads a typed date. Returns the `YYYY-MM-DD` key, `''` for an empty text,
 * `null` when the text is no date (also 31.02., which is never rolled over).
 */
export function parseDate(text: string, ctx: DateContext): string | null {
	const t = text.trim().toLowerCase();
	if (t === '') return '';

	if (t in RELATIVE_WORDS) return addDays(ctx.today, RELATIVE_WORDS[t]);

	const rel = /^([+-])\s*(\d{1,4})\s*([dtw]?)$/.exec(t);
	if (rel) {
		const n = Number(rel[2]) * (rel[3] === 'w' ? 7 : 1);
		return addDays(ctx.today, rel[1] === '-' ? -n : n);
	}

	const iso = /^(\d{4})-(\d{1,2})-(\d{1,2})$/.exec(t);
	if (iso) return validDay(Number(iso[1]), Number(iso[2]), Number(iso[3]));

	const order = dateOrder(ctx.locale);
	if (/^\d+$/.test(t)) return fromDigits(t, order, ctx);

	const parts = t.split(/[./\-,\s]+/).filter(Boolean);
	if (parts.length >= 1 && parts.length <= 3 && parts.every((p) => /^\d+$/.test(p))) {
		return fromParts(parts, order, ctx);
	}

	return weekdayOf(t, ctx.today);
}

/**
 * A text that cannot grow into another date: the field takes it on every
 * keystroke, so a paste or Playwright's `.fill()` sets the value at once.
 */
export function isCompleteDate(text: string): boolean {
	const t = text.trim();
	return (
		/^\d{4}-\d{2}-\d{2}$/.test(t) ||
		/^\d{1,2}[./\-, ]\d{1,2}[./\-, ]\d{4}$/.test(t) ||
		/^\d{8}$/.test(t)
	);
}

/**
 * Reads a typed time. Returns `HH:MM`, `''` for an empty text, `null` when
 * the text is no time of day (24:00, minutes ≥ 60).
 */
export function parseTime(text: string, ctx: { now: Date }): string | null {
	const t = text.trim().toLowerCase();
	if (t === '') return '';
	if (t === 'jetzt' || t === 'now') return timeOf(ctx.now);

	let h: number;
	let m: number;
	let suffix: string;
	const digits = /^(\d{1,4})\s*(uhr|h|am|pm|a|p)?$/.exec(t);
	const separated = /^(\d{1,2})\s*(?:[:.h]|\s)\s*(\d{1,2})\s*(uhr|h|am|pm|a|p)?$/.exec(t);
	if (digits) {
		const d = digits[1];
		suffix = digits[2] ?? '';
		if (d.length <= 2) [h, m] = [Number(d), 0];
		else [h, m] = [Number(d.slice(0, d.length - 2)), Number(d.slice(-2))];
	} else if (separated) {
		[h, m] = [Number(separated[1]), Number(separated[2])];
		suffix = separated[3] ?? '';
	} else {
		return null;
	}

	if (suffix.startsWith('a') || suffix.startsWith('p')) {
		if (h < 1 || h > 12) return null;
		h = (h % 12) + (suffix.startsWith('p') ? 12 : 0);
	}
	if (h > 23 || m > 59) return null;
	return `${String(h).padStart(2, '0')}:${String(m).padStart(2, '0')}`;
}

/** `HH:MM`, `H:MM` or four digits: complete, taken on every keystroke. */
export function isCompleteTime(text: string): boolean {
	const t = text.trim();
	return /^\d{1,2}[:.]\d{2}$/.test(t) || /^\d{4}$/.test(t);
}

/** The browser's local day, the reference for words and partial dates. */
export function todayKey(now = new Date()): string {
	return dayKeyOf(now);
}
