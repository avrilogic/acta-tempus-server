import { i18nFormat, type AppLocale } from '#lib/i18n/index.js';

/** Two-letter weekday labels by ISO weekday (1 = Monday). */
export function isoWeekdayLabels(locale: AppLocale): Record<number, string> {
	const names = i18nFormat.weekdayShortNames(locale).map((n) => n.replace('.', '').slice(0, 2));
	return {
		1: names[1],
		2: names[2],
		3: names[3],
		4: names[4],
		5: names[5],
		6: names[6],
		7: names[0]
	};
}

/** "Mo–Fr", "Mo–Do", "Mo, Mi, Fr". */
export function formatWorkDays(days: number[], locale: AppLocale): string {
	const labels = isoWeekdayLabels(locale);
	const sorted = [...new Set(days)].sort((a, b) => a - b);
	const groups: number[][] = [];
	for (const d of sorted) {
		const last = groups[groups.length - 1];
		if (last && d === last[last.length - 1] + 1) last.push(d);
		else groups.push([d]);
	}
	return groups
		.map((g) =>
			g.length >= 3
				? `${labels[g[0]]}–${labels[g[g.length - 1]]}`
				: g.map((d) => labels[d]).join(', ')
		)
		.join(', ');
}

/** Leave days with up to two decimals in the reader's notation: 2,5 / 2.5. */
export function formatDays(value: number, locale: AppLocale): string {
	return value.toLocaleString(locale === 'en' ? 'en-GB' : 'de-DE', { maximumFractionDigits: 2 });
}

/** `YYYY-MM-DD` → 24.12.2026 / 24/12/2026. */
export function formatDayKey(key: string, locale: AppLocale): string {
	const [y, m, d] = key.split('-').map(Number);
	return i18nFormat.formatDate(new Date(y, m - 1, d), locale);
}

/** `YYYY-MM-DD` → 24.12. without the year. */
export function formatDayMonth(key: string, locale: AppLocale): string {
	const [y, m, d] = key.split('-').map(Number);
	return new Intl.DateTimeFormat(locale, { day: '2-digit', month: '2-digit' }).format(
		new Date(y, m - 1, d)
	);
}
