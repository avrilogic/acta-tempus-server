import * as v from 'valibot';

const way = v.picklist(['atOnce', 'daily', 'never']);

/** /profile/notifications: per kind a switch and when its mail comes (N4, specs/027). */
export const NotificationPrefsSchema = v.object({
	team: v.boolean(),
	entries: v.boolean(),
	budget: v.boolean(),
	leave: v.boolean(),
	reminderTimer: v.boolean(),
	reminderAttendance: v.boolean(),
	reminderMissingTime: v.boolean(),
	timerHours: v.pipe(v.number(), v.integer(), v.minValue(1), v.maxValue(24)),
	mailPreset: v.picklist(['quiet', 'all', 'own']),
	teamMail: way,
	entriesMail: way,
	budgetMail: way,
	leaveMail: way,
	reminderTimerMail: way,
	reminderAttendanceMail: way,
	reminderMissingTimeMail: way,
	invitesMail: way,
	reportsMail: way
});

/** The code that shows that the address is theirs. */
export const AddressCodeSchema = v.object({
	code: v.pipe(v.string(), v.minLength(1, 'validation.codeRequired'))
});
