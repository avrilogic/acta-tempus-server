import { describe, expect, test } from 'vitest';
import { i18nFormat } from '#lib/i18n/index.js';

/** Dates and hours follow the language of the interface, German exactly as ever. */

const DAY = new Date(2026, 11, 17, 8, 5); // a Thursday
const HOUR = 3600;

describe('dates in the language of the interface', () => {
	test('German', () => {
		expect(i18nFormat.formatDate(DAY, 'de')).toBe('17.12.2026');
		expect(i18nFormat.formatDateLong(DAY, 'de')).toBe('Donnerstag, 17. Dezember 2026');
		expect(i18nFormat.formatWeekdayDay(DAY, 'de')).toBe('Do., 17.12.');
		expect(i18nFormat.formatDayMonthLong(DAY, 'de')).toBe('17. Dezember');
		expect(i18nFormat.formatMonthYear(DAY, 'de')).toBe('Dezember 2026');
		expect(i18nFormat.formatTime(DAY, 'de')).toBe('08:05');
	});

	test('English', () => {
		expect(i18nFormat.formatDate(DAY, 'en')).toBe('12/17/2026');
		expect(i18nFormat.formatDateLong(DAY, 'en')).toBe('Thursday, December 17, 2026');
		expect(i18nFormat.formatWeekdayDay(DAY, 'en')).toBe('Thu, 12/17');
		expect(i18nFormat.formatDayMonthLong(DAY, 'en')).toBe('December 17');
		expect(i18nFormat.formatMonthYear(DAY, 'en')).toBe('December 2026');
		expect(i18nFormat.formatTime(DAY, 'en')).toBe('08:05');
	});
});

describe('numbers in the language of the interface', () => {
	test('as they are, or with a fixed number of decimals', () => {
		expect(i18nFormat.formatNumber(12.5, 'de')).toBe('12,5');
		expect(i18nFormat.formatNumber(12.5, 'en')).toBe('12.5');
		expect(i18nFormat.formatNumber(1200, 'de')).toBe('1200');
		expect(i18nFormat.formatNumber(1428.5, 'de', 1)).toBe('1428,5');
		expect(i18nFormat.formatNumber(1428.5, 'en', 1)).toBe('1428.5');
		expect(i18nFormat.formatNumber(0, 'de', 1)).toBe('0,0');
	});
});

describe('hours in the language of the interface', () => {
	test('two decimals below ten hours, one from there on', () => {
		expect(i18nFormat.formatHoursShort(4.5 * HOUR, 'de')).toBe('4,50');
		expect(i18nFormat.formatHoursShort(4.5 * HOUR, 'en')).toBe('4.50');
		expect(i18nFormat.formatHoursShort(70 * HOUR, 'de')).toBe('70,0');
		expect(i18nFormat.formatHoursShort(70 * HOUR, 'en')).toBe('70.0');
	});

	test('no thousands separator, a dash for nothing', () => {
		expect(i18nFormat.formatHoursShort(1234.5 * HOUR, 'de')).toBe('1234,5');
		expect(i18nFormat.formatHoursShort(1234.5 * HOUR, 'en')).toBe('1234.5');
		expect(i18nFormat.formatHoursShort(0, 'de')).toBe('—');
		expect(i18nFormat.formatHoursShort(0, 'en')).toBe('—');
	});
});
