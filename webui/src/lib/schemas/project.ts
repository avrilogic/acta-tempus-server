import * as v from 'valibot';
import { LIMITS, PROJECT_STATUSES } from '#lib/masterdata/rules.js';

const title = v.pipe(
	v.string(),
	v.trim(),
	v.minLength(1, 'validation.titleRequired'),
	v.maxLength(LIMITS.title, 'validation.tooLong')
);

export const ProjectFormSchema = v.object({
	title,
	/** Empty: internal. */
	customerId: v.string(),
	status: v.picklist(PROJECT_STATUSES),
	budgetHours: v.pipe(
		v.number('validation.budgetRange'),
		v.minValue(0, 'validation.budgetRange'),
		v.maxValue(LIMITS.budgetHours, 'validation.budgetRange')
	),
	billable: v.boolean(),
	/** Empty: nobody. */
	lead: v.string(),
	description: v.pipe(v.string(), v.trim(), v.maxLength(LIMITS.description, 'validation.tooLong'))
});

/** The setup's first project. */
export const SaveProjectSchema = v.object({
	title,
	customerId: v.pipe(v.string(), v.minLength(1, 'validation.customerRequired'))
});
