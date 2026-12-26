import type { HTMLInputAttributes } from 'svelte/elements';

/**
 * The attributes that keep password managers out of a field, for the shared
 * `Input` and for every raw text `<input>` (spread last: `{...noFill()}`).
 *
 * A password manager takes a text field next to a password field for a login
 * form and fills both with the login of the site; saving then overwrites a
 * setting with it. This has happened for real, more than once.
 *
 * Every field opts out unless it says it belongs to a login: autocomplete
 * `username` (the e-mail on `/login`) or `current-password` (`/login`, the
 * current password on `/profile`). Chrome ignores `off` on a password but never
 * fills a saved login into `new-password`; the data attributes keep 1Password,
 * LastPass, Bitwarden and Dashlane out. A purpose such as `email` or
 * `given-name` stays (browser autofill on `/register`), the managers are still
 * kept out.
 */
export const LOGIN_FIELDS: readonly string[] = ['username', 'current-password'];

export type NoFill = {
	autocomplete?: HTMLInputAttributes['autocomplete'];
	'data-1p-ignore'?: '';
	'data-lpignore'?: 'true';
	'data-bwignore'?: '';
	'data-form-type'?: 'other';
};

export function noFill(field: { type?: string | null; autocomplete?: string | null } = {}): NoFill {
	const autocomplete = field.autocomplete ?? null;
	if (autocomplete !== null && LOGIN_FIELDS.includes(autocomplete)) return {};
	return {
		autocomplete: (field.type === 'password'
			? 'new-password'
			: (autocomplete ?? 'off')) as HTMLInputAttributes['autocomplete'],
		'data-1p-ignore': '',
		'data-lpignore': 'true',
		'data-bwignore': '',
		'data-form-type': 'other'
	};
}
