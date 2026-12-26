import { untrack } from 'svelte';
import { loadToday, type TodayAttendance } from './calls/attendance.js';
import { stopwatch } from './stopwatch.svelte.js';
import type { AttendanceRecord } from './types.js';

/** Today as the server counted it last; what runs is counted on here (specs/012). */
let _today = $state.raw<TodayAttendance>({
	day: null,
	openRecord: null,
	unresolvedPrev: null,
	todayAbsence: null,
	loadedAt: 0
});
let _tick = $state(0);

/** The state of the frame, at the start and after `refreshAll()`. */
export function initAttendance(today: TodayAttendance) {
	// It comes again with every page, when a newer one may already be here.
	if (today.loadedAt > untrack(() => _today.loadedAt)) _today = today;
}

/** After a change of the timer, which the frame does not follow. */
export async function reloadToday() {
	try {
		initAttendance((await loadToday()).attendance);
	} catch {
		// offline: the last known state stays
	}
}

export function startAttendanceTick() {
	const id = setInterval(() => _tick++, 1000);
	return () => clearInterval(id);
}

/** Seconds since an instant, counted on every second. */
function secondsSince(instant: number): number {
	void _tick;
	return Math.max(0, Math.floor((Date.now() - instant) / 1000));
}

export const attendance = {
	get day() {
		return _today.day;
	},
	get records(): AttendanceRecord[] {
		return _today.day?.records ?? [];
	},
	get openRecord() {
		return _today.openRecord;
	},
	get unresolvedPrev() {
		return _today.unresolvedPrev;
	},
	get todayAbsence() {
		return _today.todayAbsence;
	},
	get mode() {
		return _today.day?.mode ?? 'entries';
	},

	get status(): 'idle' | 'working' | 'done' {
		if (_today.openRecord) return 'working';
		if (this.records.some((r) => r.clockedOut !== null && !r.unresolved)) return 'done';
		return 'idle';
	},

	/** The counted source is running: the timer, or an open session. */
	get running(): boolean {
		return this.mode === 'entries' ? stopwatch.state === 'running' : _today.openRecord !== null;
	},

	/** Today's worked time from the counted source. */
	workedSec(): number {
		if (!_today.day) return 0;
		return _today.day.actualSec + (this.running ? secondsSince(_today.loadedAt) : 0);
	},

	/** Clocked in today, the open session included. */
	presentSec(): number {
		const finished = this.records
			.filter((r) => r.clockedOut !== null && !r.unresolved)
			.reduce((sum, r) => sum + Math.round((r.clockedOut! - r.clockedIn) / 1000), 0);
		return finished + (_today.openRecord ? secondsSince(_today.openRecord.clockedIn) : 0);
	}
};
