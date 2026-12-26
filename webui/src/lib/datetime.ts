/**
 * Local wall-clock helpers for the date and time inputs of the entry, timer
 * and calendar views. Everything is local time of the browser; the server
 * stores instants (epoch ms).
 */

const pad = (n: number) => String(n).padStart(2, '0');

/** `YYYY-MM-DD` of an instant, the value of a `DateInput` (`$lib/components/datetime`). */
export function toDateInput(ts: number): string {
	const d = new Date(ts);
	return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

/** `HH:MM` of an instant, the value of a `TimeInput` (`$lib/components/datetime`). */
export function toTimeInput(ts: number): string {
	const d = new Date(ts);
	return `${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

/**
 * Instant of a local date and time input; NaN when either is incomplete.
 * Built from the parts: `new Date('YYYY-MM-DD')` would be UTC midnight.
 */
export function fromInputs(date: string, time: string): number {
	const [y, mo, d] = date.split('-').map(Number);
	const [h, mi] = time.split(':').map(Number);
	if ([y, mo, d, h, mi].some((n) => !Number.isFinite(n))) return NaN;
	return new Date(y, mo - 1, d, h, mi, 0, 0).getTime();
}

/** Same wall-clock time `days` later (DST-safe: local calendar arithmetic). */
export function shiftDays(ts: number, days: number): number {
	const d = new Date(ts);
	d.setDate(d.getDate() + days);
	return d.getTime();
}

/** Moves an instant to another local day, keeping its time of day. */
export function onDay(ts: number, day: Date): number {
	const src = new Date(ts);
	return new Date(
		day.getFullYear(),
		day.getMonth(),
		day.getDate(),
		src.getHours(),
		src.getMinutes(),
		src.getSeconds(),
		src.getMilliseconds()
	).getTime();
}

/** Local midnight of the day of an instant. */
export function startOfDay(ts: number): Date {
	const d = new Date(ts);
	d.setHours(0, 0, 0, 0);
	return d;
}

/**
 * End of the user's latest booking today that already ended — the usual
 * start of a forgotten timer (specs/008 FR-005). Null when there is none.
 */
export function lastBookingEnd(
	entries: { userId: string; startedAt: number; durationSec: number }[],
	userId: string | undefined,
	now: number,
	/** Stempeluhr: today's latest clock-in — a task after a break starts there (specs/012). */
	notBefore: number | null = null
): number | null {
	const midnight = startOfDay(now).getTime();
	let best: number | null = null;
	for (const e of entries) {
		if (e.userId !== userId) continue;
		const end = e.startedAt + e.durationSec * 1000;
		if (end < midnight || end > now) continue;
		if (best === null || end > best) best = end;
	}
	if (best !== null && notBefore !== null && notBefore > best && notBefore <= now) {
		return notBefore;
	}
	return best;
}
