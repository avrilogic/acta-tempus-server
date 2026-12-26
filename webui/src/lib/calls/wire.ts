/**
 * Between the messages of the contract (lib/gen) and the app's own types
 * (lib/types.ts): instants are epoch ms there, days `Date` at midnight or
 * `YYYY-MM-DD`, enums words. Only lib/calls/ sees messages; pages and
 * components call the functions of lib/calls/ and get the app's types.
 */
import { timestampFromMs, timestampMs, type Timestamp } from '@bufbuild/protobuf/wkt';

/** An instant that is always set. */
export const ms = (t: Timestamp | undefined): number => (t ? timestampMs(t) : 0);
/** An instant that may be absent. */
export const msOrNull = (t: Timestamp | undefined): number | null => (t ? timestampMs(t) : null);
export const instant = (value: number | Date): Timestamp => timestampFromMs(+value);

/** `YYYY-MM-DD` → midnight of that day here. */
export function dayToDate(day: string): Date {
	const [y, m, d] = day.split('-').map(Number);
	return new Date(y, m - 1, d);
}
/** The day of a `Date` here → `YYYY-MM-DD`. */
export function dateToDay(date: Date): string {
	const two = (n: number) => String(n).padStart(2, '0');
	return `${date.getFullYear()}-${two(date.getMonth() + 1)}-${two(date.getDate())}`;
}

type Enum = Record<string, string | number>;

/**
 * The word of an enum value: `LeaveStatus.APPROVED` → `approved`. UNSPECIFIED
 * and values of a newer server are `null`.
 */
export function word<T extends string>(type: Enum, value: number): T | null {
	const name = value === 0 ? undefined : type[value];
	return typeof name === 'string' ? (name.toLowerCase() as T) : null;
}
/** The enum value of a word; absent and unknown words are UNSPECIFIED. */
export function valueOf(type: Enum, w: string | null | undefined): number {
	const value = w ? type[w.toUpperCase()] : undefined;
	return typeof value === 'number' ? value : 0;
}
