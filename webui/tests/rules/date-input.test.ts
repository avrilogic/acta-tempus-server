import { describe, expect, test } from 'vitest';
import { isCompleteDate, isCompleteTime, parseDate, parseTime } from '#lib/datetime-input/parse.js';
import {
	dateOrder,
	formatDateField,
	formatDateLong,
	isDayKey,
	isTimeValue,
	weekdayShort
} from '#lib/datetime-input/format.js';
import { clampDay, stepDay, stepMonth, stepTime } from '#lib/datetime-input/step.js';

/**
 * What the own date and time fields read and how their keys step (specs/011,
 * plan D2, D3), against the pure modules without a browser. Run alone with
 * `E2E_BASE_URL=http://localhost:1` so no server starts.
 */

const TODAY = '2026-11-19'; // a Thursday
const de = { locale: 'de', today: TODAY };
const en = { locale: 'en', today: TODAY };

describe('date grammar', () => {
	test('numbers in the German order', () => {
		expect(parseDate('19.11.2026', de)).toBe('2026-11-19');
		expect(parseDate('1.2.2026', de)).toBe('2026-02-01');
		expect(parseDate('24.12', de)).toBe('2026-12-24');
		expect(parseDate('24.12.', de)).toBe('2026-12-24');
		expect(parseDate('24.12.26', de)).toBe('2026-12-24');
		expect(parseDate('3', de)).toBe('2026-11-03');
		expect(parseDate('24 12', de)).toBe('2026-12-24');
		expect(parseDate('24,12', de)).toBe('2026-12-24');
		expect(parseDate('24/12/2026', de)).toBe('2026-12-24');
	});

	test('digits alone', () => {
		expect(parseDate('7', de)).toBe('2026-11-07');
		expect(parseDate('412', de)).toBe('2026-12-04');
		expect(parseDate('2412', de)).toBe('2026-12-24');
		expect(parseDate('241226', de)).toBe('2026-12-24');
		expect(parseDate('24122026', de)).toBe('2026-12-24');
		expect(parseDate('20261224', de)).toBe('2026-12-24');
		expect(parseDate('24122', de)).toBeNull();
	});

	test('ISO form in every language', () => {
		expect(parseDate('2026-11-19', de)).toBe('2026-11-19');
		expect(parseDate('2026-1-9', en)).toBe('2026-01-09');
		expect(parseDate('2026.11.19', de)).toBe('2026-11-19');
	});

	test('two-digit years in the hundred years around today', () => {
		expect(parseDate('1.1.98', de)).toBe('1998-01-01');
		expect(parseDate('1.1.75', de)).toBe('2075-01-01');
		expect(parseDate('1.1.76', de)).toBe('1976-01-01');
		expect(parseDate('1.1.00', de)).toBe('2000-01-01');
	});

	test('days that do not exist are errors, never rolled over', () => {
		expect(parseDate('31.02.2026', de)).toBeNull();
		expect(parseDate('29.02.2026', de)).toBeNull();
		expect(parseDate('29.02.2028', de)).toBe('2028-02-29');
		expect(parseDate('32', de)).toBeNull();
		expect(parseDate('1.13', de)).toBeNull();
		expect(parseDate('0.1', de)).toBeNull();
		expect(parseDate('19.11.0226', de)).toBeNull();
		expect(parseDate('19.11.2', de)).toBeNull();
		expect(parseDate('Quatsch', de)).toBeNull();
	});

	test('words of both languages', () => {
		expect(parseDate('heute', de)).toBe('2026-11-19');
		expect(parseDate('Gestern', de)).toBe('2026-11-18');
		expect(parseDate('morgen', de)).toBe('2026-11-20');
		expect(parseDate('übermorgen', de)).toBe('2026-11-21');
		expect(parseDate('vorgestern', de)).toBe('2026-11-17');
		expect(parseDate('yesterday', de)).toBe('2026-11-18');
		expect(parseDate('tomorrow', en)).toBe('2026-11-20');
	});

	test('weekdays are days of the current week, Monday to Sunday', () => {
		expect(parseDate('mo', de)).toBe('2026-11-16');
		expect(parseDate('Montag', de)).toBe('2026-11-16');
		expect(parseDate('di', de)).toBe('2026-11-17');
		expect(parseDate('Do.', de)).toBe('2026-11-19');
		expect(parseDate('fr', de)).toBe('2026-11-20');
		expect(parseDate('so', de)).toBe('2026-11-22');
		expect(parseDate('thu', en)).toBe('2026-11-19');
		expect(parseDate('sun', en)).toBe('2026-11-22');
		// One letter is too little: Samstag or Sonntag?
		expect(parseDate('s', de)).toBeNull();
	});

	test('days from today', () => {
		expect(parseDate('+3', de)).toBe('2026-11-22');
		expect(parseDate('-2', de)).toBe('2026-11-17');
		expect(parseDate('+ 14', de)).toBe('2026-12-03');
		expect(parseDate('+2w', de)).toBe('2026-12-03');
	});

	test('English reads month before day', () => {
		expect(dateOrder('en')).toEqual(['month', 'day', 'year']);
		expect(dateOrder('de')).toEqual(['day', 'month', 'year']);
		expect(parseDate('11/19/2026', en)).toBe('2026-11-19');
		expect(parseDate('12/24', en)).toBe('2026-12-24');
		expect(parseDate('1224', en)).toBe('2026-12-24');
		expect(parseDate('19/11/2026', en)).toBeNull();
	});

	test('an empty text is no value, not an error', () => {
		expect(parseDate('', de)).toBe('');
		expect(parseDate('   ', de)).toBe('');
	});

	test('complete forms are taken while typing', () => {
		expect(isCompleteDate('2026-11-19')).toBe(true);
		expect(isCompleteDate('19.11.2026')).toBe(true);
		expect(isCompleteDate('24122026')).toBe(true);
		expect(isCompleteDate('19.11.20')).toBe(false);
		expect(isCompleteDate('2026-11-1')).toBe(false);
		expect(isCompleteDate('19.11')).toBe(false);
	});
});

describe('date display', () => {
	test('format, weekday and long form follow the language', () => {
		expect(formatDateField('2026-11-19', 'de')).toBe('19.11.2026');
		expect(formatDateField('2026-11-19', 'en')).toBe('11/19/2026');
		expect(formatDateField('', 'de')).toBe('');
		expect(formatDateField('2026-02-31', 'de')).toBe('');
		expect(weekdayShort('2026-11-19', 'de')).toBe('Do');
		expect(weekdayShort('2026-11-19', 'en')).toBe('Thu');
		expect(formatDateLong('2026-11-19', 'de')).toBe('Donnerstag, 19. November 2026');
		expect(isDayKey('2026-11-19')).toBe(true);
		expect(isDayKey('2026-11-31')).toBe(false);
	});
});

describe('time grammar', () => {
	const now = new Date(2026, 10, 19, 10, 7);
	const t = (text: string) => parseTime(text, { now });

	test('hours, hours and minutes, with and without separator', () => {
		expect(t('8')).toBe('08:00');
		expect(t('17')).toBe('17:00');
		expect(t('830')).toBe('08:30');
		expect(t('0830')).toBe('08:30');
		expect(t('1745')).toBe('17:45');
		expect(t('8:30')).toBe('08:30');
		expect(t('8:5')).toBe('08:05');
		expect(t('8.30')).toBe('08:30');
		expect(t('8h30')).toBe('08:30');
		expect(t('8 30')).toBe('08:30');
		expect(t('8 Uhr')).toBe('08:00');
		expect(t('8h')).toBe('08:00');
		expect(t('0')).toBe('00:00');
		expect(t('23:59')).toBe('23:59');
	});

	test('am and pm', () => {
		expect(t('8pm')).toBe('20:00');
		expect(t('12am')).toBe('00:00');
		expect(t('12pm')).toBe('12:00');
		expect(t('8:30 am')).toBe('08:30');
		expect(t('13pm')).toBeNull();
	});

	test('now', () => {
		expect(t('jetzt')).toBe('10:07');
		expect(t('now')).toBe('10:07');
	});

	test('no time of day', () => {
		expect(t('24:00')).toBeNull();
		expect(t('25')).toBeNull();
		expect(t('8:60')).toBeNull();
		expect(t('12345')).toBeNull();
		expect(t('8,5')).toBeNull();
		expect(t('acht')).toBeNull();
		expect(t('')).toBe('');
	});

	test('complete forms are taken while typing', () => {
		expect(isCompleteTime('08:30')).toBe(true);
		expect(isCompleteTime('8:30')).toBe(true);
		expect(isCompleteTime('0830')).toBe(true);
		expect(isCompleteTime('8:3')).toBe(false);
		expect(isCompleteTime('83')).toBe(false);
		expect(isTimeValue('08:30')).toBe(true);
		expect(isTimeValue('8:30')).toBe(false);
	});
});

describe('keys', () => {
	const opts = { today: TODAY };

	test('days and months', () => {
		expect(stepDay('2026-11-30', 1, opts)).toBe('2026-12-01');
		expect(stepDay('2026-01-01', -1, opts)).toBe('2025-12-31');
		expect(stepDay('', 1, opts)).toBe(TODAY);
		expect(stepMonth('2026-01-31', 1, opts)).toBe('2026-02-28');
		expect(stepMonth('2026-12-15', 1, opts)).toBe('2027-01-15');
		expect(stepMonth('2026-01-15', -1, opts)).toBe('2025-12-15');
		expect(stepMonth('2026-03-31', -13, opts)).toBe('2025-02-28');
	});

	test('min and max stop the steps', () => {
		const bounded = { ...opts, min: '2026-11-01', max: TODAY };
		expect(stepDay(TODAY, 1, bounded)).toBe(TODAY);
		expect(stepMonth('2026-11-05', -1, bounded)).toBe('2026-11-01');
		expect(clampDay('2027-01-01', bounded)).toBe(TODAY);
	});

	test('quarter hours, minutes and hours, around midnight', () => {
		const now = new Date(2026, 10, 19, 10, 7);
		const q = (v: string, dir: 1 | -1) => stepTime(v, dir, { step: 15, snap: true, now });
		expect(q('08:07', 1)).toBe('08:15');
		expect(q('08:15', 1)).toBe('08:30');
		expect(q('08:07', -1)).toBe('08:00');
		expect(q('08:00', -1)).toBe('07:45');
		expect(q('23:50', 1)).toBe('00:00');
		expect(q('00:00', -1)).toBe('23:45');
		expect(q('', 1)).toBe('10:15');
		expect(stepTime('08:07', 1, { step: 1, snap: false, now })).toBe('08:08');
		expect(stepTime('00:00', -1, { step: 1, snap: false, now })).toBe('23:59');
		expect(stepTime('08:07', 1, { step: 60, snap: false, now })).toBe('09:07');
	});
});
