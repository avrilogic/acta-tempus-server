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
		/** Whoever comes from a provider needs no password. */
		arrived: v.boolean(),
		password: v.string(),
		/** From the mail, in the second step. */
		code: v.string()
	}),
	v.forward(
		v.partialCheck(
			[['arrived'], ['password']],
			(input) => input.arrived || input.password.length >= 8,
			'validation.passwordMin'
		),
		['password']
	),
	v.forward(
		v.partialCheck(
			[['team'], ['orgName']],
			(input) => !input.team || input.orgName !== '',
			'validation.nameRequired'
		),
		['orgName']
	)
);

/** /connect: `own` is the account that is signed in. */
export const ConnectSchema = v.pipe(
	v.object({
		own: v.boolean(),
		needsPassword: v.boolean(),
		email: v.pipe(v.string(), v.trim()),
		password: v.string()
	}),
	v.forward(
		v.partialCheck(
			[['own'], ['email']],
			(input) => input.own || v.is(email, input.email),
			'validation.emailInvalid'
		),
		['email']
	),
	v.forward(
		v.partialCheck(
			[['needsPassword'], ['password']],
			(input) => !input.needsPassword || input.password !== '',
			'validation.passwordRequired'
		),
		['password']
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
