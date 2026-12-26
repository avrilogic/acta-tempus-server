import * as v from 'valibot';

export const email = v.pipe(v.string(), v.trim(), v.email('validation.emailInvalid'));
export const newPassword = v.pipe(v.string(), v.minLength(8, 'validation.passwordMin'));
export const firstName = v.pipe(
	v.string(),
	v.trim(),
	v.minLength(1, 'validation.firstNameRequired')
);
export const lastName = v.pipe(v.string(), v.trim(), v.minLength(1, 'validation.lastNameRequired'));

export const LoginSchema = v.object({
	email,
	password: v.pipe(v.string(), v.minLength(1, 'validation.passwordRequired'))
});

const orgFields = {
	orgName: v.pipe(v.string(), v.trim(), v.maxLength(80, 'validation.tooLong')),
	/** Empty: made from the name. */
	orgSlug: v.pipe(v.string(), v.trim())
};

/** /register; `team` is the switch above the form. */
export const RegisterSchema = v.pipe(
	v.object({
		team: v.boolean(),
		...orgFields,
		firstName,
		lastName,
		email,
		password: newPassword,
		/** From the mail, in the second step. */
		code: v.string()
	}),
	v.forward(
		v.partialCheck(
			[['team'], ['orgName']],
			(input) => !input.team || input.orgName !== '',
			'validation.nameRequired'
		),
		['orgName']
	)
);

/** A further organisation of somebody who has an account. */
export const NewOrganizationSchema = v.object({
	...orgFields,
	orgName: v.pipe(orgFields.orgName, v.minLength(1, 'validation.nameRequired'))
});

export const ForgottenSchema = v.object({ email });
export const PasswordByCodeSchema = v.object({
	code: v.pipe(v.string(), v.minLength(1, 'validation.codeRequired')),
	password: newPassword
});
