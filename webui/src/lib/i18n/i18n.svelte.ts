import { de, type MessageKey } from './messages/de.js';
import { en } from './messages/en.js';
import { FALLBACK_LOCALE, type AppLocale } from './types.js';
import * as fmt from './format.js';

const catalogs: Record<AppLocale, Record<MessageKey, string>> = { de, en };

let locale = $state<AppLocale>(FALLBACK_LOCALE);

function interpolate(template: string, params?: Record<string, string | number>): string {
	if (!params) return template;
	return template.replace(/\{(\w+)\}/g, (_, key: string) =>
		params[key] !== undefined ? String(params[key]) : `{${key}}`
	);
}

/** Also takes what is no key, e.g. a sentence of the server at a form's field: it comes back as it is. */
function translate(key: MessageKey | string, params?: Record<string, string | number>): string {
	const loc = locale;
	const primary = catalogs[loc][key as MessageKey];
	const fallback = catalogs[FALLBACK_LOCALE][key as MessageKey];
	const text = primary ?? fallback ?? key;
	return interpolate(text, params);
}

export const i18n = {
	get locale(): AppLocale {
		return locale;
	},
	setLocale(next: AppLocale) {
		locale = next;
	},
	t: translate,
	formatDate: (dt: Date) => fmt.formatDate(dt, locale),
	formatDateLong: (dt: Date) => fmt.formatDateLong(dt, locale),
	formatMonthYear: (dt: Date) => fmt.formatMonthYear(dt, locale),
	formatDayMonthLong: (dt: Date) => fmt.formatDayMonthLong(dt, locale),
	formatWeekdayDay: (dt: Date) => fmt.formatWeekdayDay(dt, locale),
	formatTime: (dt: Date) => fmt.formatTime(dt, locale),
	formatNumber: (value: number, digits?: number) => fmt.formatNumber(value, locale, digits),
	formatHoursShort: (sec: number) => fmt.formatHoursShort(sec, locale),
	weekdayShortNames: () => fmt.weekdayShortNames(locale),
	weekdayLongNames: () => fmt.weekdayLongNames(locale),
	monthNames: () => fmt.monthNames(locale),
	compare: (a: string, b: string) => fmt.compareLocale(a, b, locale)
};

/** Server-safe translator for a fixed locale (no reactivity). */
export function createTranslator(loc: AppLocale) {
	return (key: MessageKey | string, params?: Record<string, string | number>) => {
		const primary = catalogs[loc][key as MessageKey];
		const fallback = catalogs[FALLBACK_LOCALE][key as MessageKey];
		return interpolate(primary ?? fallback ?? key, params);
	};
}
