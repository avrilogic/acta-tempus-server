export type { AppLocale } from './types.js';
export type { MessageKey } from './messages/de.js';
export {
	APP_LOCALES,
	DEFAULT_LOCALE,
	FALLBACK_LOCALE,
	LOCALE_COOKIE,
	isAppLocale
} from './types.js';
export { resolveLocale, localeFromAcceptLanguage, localeLabel } from './resolve.js';
export { i18n, createTranslator } from './i18n.svelte.js';
export * as i18nFormat from './format.js';
