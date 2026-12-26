import * as v from 'valibot';
import { LIMITS } from '#lib/masterdata/rules.js';
import { colorField } from './customer.js';

export const ActivityFormSchema = v.object({
	name: v.pipe(
		v.string(),
		v.trim(),
		v.minLength(1, 'validation.nameRequired'),
		v.maxLength(LIMITS.activityName, 'validation.tooLong')
	),
	color: colorField
});
