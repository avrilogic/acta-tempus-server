import * as v from 'valibot';

/** What the entry dialog checks before it saves; the messages are keys of the i18n. */
export const EntrySchema = v.object({
	projectId: v.pipe(v.string(), v.minLength(1, 'validation.projectRequired')),
	activityId: v.pipe(v.string(), v.minLength(1, 'validation.activityRequired')),
	date: v.pipe(v.string(), v.regex(/^\d{4}-\d{2}-\d{2}$/, 'validation.dateInvalid')),
	startTime: v.pipe(v.string(), v.regex(/^\d{2}:\d{2}$/, 'validation.timeInvalid')),
	durationSec: v.pipe(v.number(), v.minValue(60, 'validation.durationMin'))
});
