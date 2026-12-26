import * as v from 'valibot';
import { COLOR_PATTERN, LIMITS } from '#lib/masterdata/rules.js';

/** A `#RRGGBB` colour; empty keeps the default (specs/015 FR-022). */
export const colorField = v.pipe(
	v.string(),
	v.trim(),
	v.check((c) => c === '' || COLOR_PATTERN.test(c), 'validation.color')
);

export const CustomerFormSchema = v.object({
	name: v.pipe(
		v.string(),
		v.trim(),
		v.minLength(1, 'validation.nameRequired'),
		v.maxLength(LIMITS.name, 'validation.tooLong')
	),
	shortName: v.pipe(v.string(), v.trim(), v.maxLength(LIMITS.shortName, 'validation.tooLong')),
	city: v.pipe(v.string(), v.trim(), v.maxLength(LIMITS.city, 'validation.tooLong')),
	color: colorField
});
