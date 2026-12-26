import * as v from 'valibot';

/** /profile/notifications: one switch per kind, plus the timer threshold (N4). */
export const NotificationPrefsSchema = v.object({
	team: v.boolean(),
	entries: v.boolean(),
	budget: v.boolean(),
	leave: v.boolean(),
	reminderTimer: v.boolean(),
	reminderAttendance: v.boolean(),
	reminderMissingTime: v.boolean(),
	timerHours: v.pipe(v.number(), v.integer(), v.minValue(1), v.maxValue(24))
});
