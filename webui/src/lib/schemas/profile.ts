import * as v from 'valibot';
import { firstName, lastName, newPassword } from './auth.js';

/** /profile → own data. */
export const ProfileSchema = v.object({
	firstName,
	lastName,
	jobTitle: v.pipe(v.string(), v.trim()),
	/** Empty: from the names. */
	initials: v.pipe(v.string(), v.trim(), v.toUpperCase(), v.maxLength(3, 'validation.tooLong')),
	color: v.string(),
	locale: v.picklist(['de', 'en'])
});

export const ChangePasswordSchema = v.pipe(
	v.object({
		/** An account without one gets its first. */
		hasPassword: v.boolean(),
		currentPassword: v.string(),
		newPassword,
		confirmPassword: v.string()
	}),
	v.forward(
		v.partialCheck(
			[['hasPassword'], ['currentPassword']],
			(input) => !input.hasPassword || input.currentPassword !== '',
			'validation.passwordRequired'
		),
		['currentPassword']
	),
	v.forward(
		v.partialCheck(
			[['newPassword'], ['confirmPassword']],
			(input) => input.newPassword === input.confirmPassword,
			'validation.passwordMismatch'
		),
		['confirmPassword']
	)
);
