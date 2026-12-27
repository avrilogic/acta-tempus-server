import { type ClassValue, clsx } from 'clsx';
import { twMerge } from 'tailwind-merge';

export function cn(...inputs: ClassValue[]) {
	return twMerge(clsx(inputs));
}

// shadcn-svelte utility types
export type WithElementRef<T, E extends HTMLElement = HTMLElement> = T & {
	ref?: E | null;
};

export type WithoutChildren<T> = Omit<T, 'children'>;
export type WithoutChild<T> = Omit<T, 'child'>;
export type WithoutChildrenOrChild<T> = Omit<T, 'children' | 'child'>;

const pad = (n: number) => String(n).padStart(2, '0');

export const formatHMS = (sec: number) => {
	const h = Math.floor(sec / 3600);
	const m = Math.floor((sec % 3600) / 60);
	const s = Math.floor(sec % 60);
	return `${pad(h)}:${pad(m)}:${pad(s)}`;
};

export const formatHM = (sec: number) => {
	const h = Math.floor(sec / 3600);
	const m = Math.floor((sec % 3600) / 60);
	return `${pad(h)}:${pad(m)}`;
};

/** Local calendar date YYYY-MM-DD (not UTC). */
export function localDateKey(date: Date): string {
	const y = date.getFullYear();
	const m = String(date.getMonth() + 1).padStart(2, '0');
	const d = String(date.getDate()).padStart(2, '0');
	return `${y}-${m}-${d}`;
}

/**
 * Target still to be worked on an attendance day: the target less what leave,
 * sickness or another absence covers. Summed over days it equals actual −
 * balance (specs/010 FR-001).
 */
export function remainingTargetSec(day: { targetSec: number; creditSec: number }): number {
	return Math.max(0, day.targetSec - day.creditSec);
}

export const getISOWeek = (date: Date) => {
	const d = new Date(Date.UTC(date.getFullYear(), date.getMonth(), date.getDate()));
	const dayNum = d.getUTCDay() || 7;
	d.setUTCDate(d.getUTCDate() + 4 - dayNum);
	const yearStart = new Date(Date.UTC(d.getUTCFullYear(), 0, 1));
	return Math.ceil(((d.getTime() - yearStart.getTime()) / 86400000 + 1) / 7);
};

export const getMonday = (date: Date) => {
	const d = new Date(date);
	const day = d.getDay() || 7;
	d.setDate(d.getDate() - day + 1);
	d.setHours(0, 0, 0, 0);
	return d;
};

export const sameDay = (a: Date, b: Date) =>
	a.getFullYear() === b.getFullYear() &&
	a.getMonth() === b.getMonth() &&
	a.getDate() === b.getDate();
