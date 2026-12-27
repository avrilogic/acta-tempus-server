import type { AppLocale } from './types.js';

const pad = (n: number) => String(n).padStart(2, '0');

export function formatDate(dt: Date, locale: AppLocale): string {
	return new Intl.DateTimeFormat(locale, {
		day: '2-digit',
		month: '2-digit',
		year: 'numeric'
	}).format(dt);
}

export function formatDateLong(dt: Date, locale: AppLocale): string {
	return new Intl.DateTimeFormat(locale, {
		weekday: 'long',
		day: 'numeric',
		month: 'long',
		year: 'numeric'
	}).format(dt);
}

/** `Dezember 2026` / `December 2026`. */
export function formatMonthYear(dt: Date, locale: AppLocale): string {
	return new Intl.DateTimeFormat(locale, { month: 'long', year: 'numeric' }).format(dt);
}

/** `17. Dezember` / `December 17`. */
export function formatDayMonthLong(dt: Date, locale: AppLocale): string {
	return new Intl.DateTimeFormat(locale, { day: 'numeric', month: 'long' }).format(dt);
}

/** `Do., 17.12.` / `Thu, 12/17`. */
export function formatWeekdayDay(dt: Date, locale: AppLocale): string {
	return new Intl.DateTimeFormat(locale, {
		weekday: 'short',
		day: '2-digit',
		month: '2-digit'
	}).format(dt);
}

export function formatTime(dt: Date, locale: AppLocale): string {
	return new Intl.DateTimeFormat(locale, {
		hour: '2-digit',
		minute: '2-digit',
		hour12: false
	}).format(dt);
}

/** Short weekday labels Sun–Sat (index 0 = Sunday). */
export function weekdayShortNames(locale: AppLocale): string[] {
	const base = new Date(Date.UTC(2024, 0, 7)); // Sunday
	return Array.from({ length: 7 }, (_, i) => {
		const d = new Date(base);
		d.setUTCDate(base.getUTCDate() + i);
		return new Intl.DateTimeFormat(locale, { weekday: 'short', timeZone: 'UTC' }).format(d);
	});
}

/** Long weekday labels Sun–Sat. */
export function weekdayLongNames(locale: AppLocale): string[] {
	const base = new Date(Date.UTC(2024, 0, 7));
	return Array.from({ length: 7 }, (_, i) => {
		const d = new Date(base);
		d.setUTCDate(base.getUTCDate() + i);
		return new Intl.DateTimeFormat(locale, { weekday: 'long', timeZone: 'UTC' }).format(d);
	});
}

/** Month names Jan–Dec. */
export function monthNames(locale: AppLocale): string[] {
	return Array.from({ length: 12 }, (_, i) =>
		new Intl.DateTimeFormat(locale, { month: 'long', timeZone: 'UTC' }).format(
			new Date(Date.UTC(2024, i, 1))
		)
	);
}

/**
 * `12,5` / `12.5`, without thousands separators; with `digits` always that many
 * decimals. `toFixed`, because `Intl` rounds some halves the other way.
 */
export function formatNumber(value: number, locale: AppLocale, digits?: number): string {
	const text = digits === undefined ? String(value) : value.toFixed(digits);
	return locale === 'de' ? text.replace('.', ',') : text;
}

/** Hours: `4,50` / `4.50`, from ten on `70,0` / `70.0`. */
export function formatHoursShort(sec: number, locale: AppLocale): string {
	const h = sec / 3600;
	if (h === 0) return '—';
	return formatNumber(h, locale, h >= 10 ? 1 : 2);
}

export function compareLocale(a: string, b: string, locale: AppLocale): number {
	return a.localeCompare(b, locale);
}

/** Keep HMS/HM numeric pads locale-independent (timers). */
export function formatHMS(sec: number): string {
	const h = Math.floor(sec / 3600);
	const m = Math.floor((sec % 3600) / 60);
	const s = Math.floor(sec % 60);
	return `${pad(h)}:${pad(m)}:${pad(s)}`;
}

export function formatHM(sec: number): string {
	const h = Math.floor(sec / 3600);
	const m = Math.floor((sec % 3600) / 60);
	return `${pad(h)}:${pad(m)}`;
}
