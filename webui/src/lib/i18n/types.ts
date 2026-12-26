export const APP_LOCALES = ['de', 'en'] as const;
export type AppLocale = (typeof APP_LOCALES)[number];

export const DEFAULT_LOCALE: AppLocale = 'de';
export const FALLBACK_LOCALE: AppLocale = 'de';

export const LOCALE_COOKIE = 'locale';

export function isAppLocale(value: unknown): value is AppLocale {
	return typeof value === 'string' && (APP_LOCALES as readonly string[]).includes(value);
}
