import { tick } from 'svelte';
import { parseDate as parseCalendarDate, type DateValue } from '@internationalized/date';
import { isDayKey } from '#lib/datetime-input/format.js';

/** `YYYY-MM-DD` → the calendar's date value; undefined for no day. */
export function toCalendarDate(key: string | null | undefined): DateValue | undefined {
	return key && isDayKey(key) ? parseCalendarDate(key) : undefined;
}

/** The calendar's date value → `YYYY-MM-DD`. */
export function toDayKey(date: DateValue): string {
	return date.toString().slice(0, 10);
}

/** ISO weekday of a calendar date: 1 = Monday … 7 = Sunday. */
function isoWeekday(date: DateValue): number {
	const day = date.toDate('UTC').getUTCDay();
	return day === 0 ? 7 : day;
}

/**
 * The keys of the WAI-ARIA date picker dialog that bits-ui's calendar leaves
 * out (it handles arrows, Enter and Space): Page up/down one month, with Shift
 * one year, Home/End to Monday/Sunday of the week (specs/011 D5). Moves the
 * calendar's placeholder, which pages the month and makes the day the
 * focusable one, then focuses it once it is rendered.
 */
export function handleExtraCalendarKeys(
	event: KeyboardEvent,
	ctx: {
		root: HTMLElement | null;
		min?: DateValue;
		max?: DateValue;
		setPlaceholder: (date: DateValue) => void;
	}
) {
	const target = event.target as HTMLElement | null;
	const current = target?.hasAttribute('data-bits-day') ? target.getAttribute('data-value') : null;
	if (!current) return;
	const date = parseCalendarDate(current.slice(0, 10));
	let next: DateValue;
	switch (event.key) {
		case 'PageUp':
			next = event.shiftKey ? date.subtract({ years: 1 }) : date.subtract({ months: 1 });
			break;
		case 'PageDown':
			next = event.shiftKey ? date.add({ years: 1 }) : date.add({ months: 1 });
			break;
		case 'Home':
			next = date.subtract({ days: isoWeekday(date) - 1 });
			break;
		case 'End':
			next = date.add({ days: 7 - isoWeekday(date) });
			break;
		default:
			return;
	}
	event.preventDefault();
	if (ctx.min && next.compare(ctx.min) < 0) next = ctx.min;
	if (ctx.max && next.compare(ctx.max) > 0) next = ctx.max;
	ctx.setPlaceholder(next);
	const key = toDayKey(next);
	tick().then(() => {
		const cells = [
			...(ctx.root?.querySelectorAll<HTMLElement>(`[data-bits-day][data-value^="${key}"]`) ?? [])
		];
		(cells.find((c) => !c.hasAttribute('data-outside-month')) ?? cells[0])?.focus();
	});
}
