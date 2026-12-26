import * as v from 'valibot';

export const WorktimeSettingsSchema = v.object({
	weeklyHoursTarget: v.pipe(
		v.number(),
		v.minValue(1, 'validation.hoursMin'),
		v.maxValue(168, 'validation.hoursMax')
	),
	/** 1 (Monday) to 7. */
	workDays: v.pipe(
		v.array(v.pipe(v.number(), v.minValue(1), v.maxValue(7))),
		v.minLength(1, 'validation.workDaysMin')
	)
});

export type WorktimeSettings = v.InferOutput<typeof WorktimeSettingsSchema>;
