import { toast } from 'svelte-sonner';
import { errorMessage } from '#lib/api.js';
import { addAbsence, deleteAbsence } from '#lib/calls/attendance.js';
import * as calls from '#lib/calls/leave.js';
import { refreshAll } from '#lib/refresh.svelte.js';
import { i18n } from '#lib/i18n/index.js';
import { openLeaveDialog } from '#lib/appstate.svelte.js';
import { formatDays } from '#lib/leave/format.js';
import type { LeaveRow } from '#lib/leave/requests.js';

/**
 * What the day menus of the calendar do with leave (specs/010 US3 scenario
 * 5): open the dialog, a half day of leave, half or whole again, withdraw
 * with an undo, report sick. Shared by the month, the week and the year.
 */

const UNDO_MS = 10_000;

/** Makes a change and loads again, then `done` says so; a refusal is a toast. */
async function run<T>(action: () => Promise<T>, done?: (result: T) => void) {
	try {
		const result = await action();
		await refreshAll();
		done?.(result);
	} catch (err) {
		toast.error(errorMessage(err, i18n.t('leave.toast.failed')));
	}
}

export function recordLeave(from: string, to = from) {
	openLeaveDialog({ from, to });
}

export function editLeave(leave: LeaveRow) {
	openLeaveDialog({
		from: leave.from,
		to: leave.to,
		halfStart: leave.halfStart,
		halfEnd: leave.halfEnd,
		leave
	});
}

const undo = (action: () => Promise<unknown>) => ({
	label: i18n.t('entryMenu.undo'),
	onClick: () => void run(action)
});

/** A free working day becomes half a day of leave, without the dialog. */
export function recordHalfDay(day: string) {
	return run(
		() => calls.createLeave({ from: day, to: day, halfStart: true, halfEnd: false }),
		(created) =>
			toast.success(
				i18n.t(
					created.status === 'requested' ? 'leave.toast.halfDayRequested' : 'leave.toast.halfDay'
				),
				{ duration: UNDO_MS, action: undo(() => calls.withdrawLeave(created)) }
			)
	);
}

/** One day of a leave half or whole again; a day inside the range splits it. */
export function setLeaveHalfDay(leave: LeaveRow, day: string, half: boolean) {
	return run(
		() => calls.setHalfDay(leave, day, half),
		() => toast.success(i18n.t(half ? 'leave.toast.half' : 'leave.toast.full'))
	);
}

/** Withdraws the whole leave; "Rückgängig" records the same range again. */
export function withdrawLeave(leave: LeaveRow) {
	const { from, to, halfStart, halfEnd, note } = leave;
	return run(
		() => calls.withdrawLeave(leave),
		() =>
			toast.success(i18n.t('leave.toast.withdrawn'), {
				duration: UNDO_MS,
				action: undo(() => calls.createLeave({ from, to, halfStart, halfEnd, note }))
			})
	);
}

/** Sick on a day; on a day of leave it returns the leave day (§ 9 BUrlG, FR-012). */
export function reportSick(day: string, onLeave: boolean) {
	return run(
		() => addAbsence({ date: day, type: 'sick' }),
		(id) =>
			toast.success(i18n.t(onLeave ? 'leave.toast.sickOnLeave' : 'leave.toast.sick'), {
				duration: onLeave ? UNDO_MS : undefined,
				action: undo(() => deleteAbsence(id))
			})
	);
}

/** "4 Urlaubstage", "1 Urlaubstag", "0,5 Urlaubstage". */
export function leaveDaysLabel(days: number) {
	void i18n.locale;
	return days === 1
		? i18n.t('leave.days.one')
		: i18n.t('leave.days.other', { days: formatDays(days, i18n.locale) });
}
