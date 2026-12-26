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

export const RegisterSchema = v.pipe(
	v.object({ firstName, lastName, email, password: newPassword, passwordConfirm: v.string() }),
	v.forward(
		v.partialCheck(
			[['password'], ['passwordConfirm']],
			(input) => input.password === input.passwordConfirm,
			'validation.passwordMismatch'
		),
		['passwordConfirm']
	)
);
