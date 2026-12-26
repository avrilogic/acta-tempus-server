import {
	APP_LOCALES,
	DEFAULT_LOCALE,
	FALLBACK_LOCALE,
	isAppLocale,
	type AppLocale
} from './types.js';

/** Parse Accept-Language into the first supported app locale. */
export function localeFromAcceptLanguage(header: string | null): AppLocale | null {
	if (!header) return null;
	const parts = header.split(',').map((p) => {
		const [tag, qPart] = p.trim().split(';');
		const q = qPart?.startsWith('q=') ? Number(qPart.slice(2)) : 1;
		return { tag: tag.toLowerCase(), q: Number.isFinite(q) ? q : 1 };
	});
	parts.sort((a, b) => b.q - a.q);
	for (const { tag } of parts) {
		const primary = tag.split('-')[0];
		if (isAppLocale(primary)) return primary;
		if (isAppLocale(tag)) return tag;
	}
	return null;
}

/**
 * Priority: user.locale → cookie → Accept-Language → orgDefault → DEFAULT.
 */
export function resolveLocale(opts: {
	userLocale?: string | null;
	cookieLocale?: string | null;
	acceptLanguage?: string | null;
	orgDefaultLocale?: string | null;
}): AppLocale {
	if (isAppLocale(opts.userLocale)) return opts.userLocale;
	if (isAppLocale(opts.cookieLocale)) return opts.cookieLocale;
	const fromHeader = localeFromAcceptLanguage(opts.acceptLanguage ?? null);
	if (fromHeader) return fromHeader;
	if (isAppLocale(opts.orgDefaultLocale)) return opts.orgDefaultLocale;
	return DEFAULT_LOCALE;
}

export function localeLabel(locale: AppLocale): string {
	return locale === 'de' ? 'Deutsch' : 'English';
}

export { APP_LOCALES, DEFAULT_LOCALE, FALLBACK_LOCALE, isAppLocale };
