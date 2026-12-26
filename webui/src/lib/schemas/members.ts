import * as v from 'valibot';
import { email, firstName, lastName, newPassword } from './auth.js';

const text = v.pipe(v.string(), v.trim());
const teamRole = v.picklist(['member', 'orgadmin']);

export type TeamRole = v.InferOutput<typeof teamRole>;

/** /settings/users → a new account in the organisation. */
export const AccountSchema = v.object({
	firstName,
	lastName,
	email,
	username: v.pipe(text, v.minLength(1, 'validation.usernameRequired')),
	jobTitle: text,
	password: newPassword,
	role: teamRole
});

export type Account = v.InferOutput<typeof AccountSchema>;

export const EMPTY_ACCOUNT: Account = {
	firstName: '',
	lastName: '',
	email: '',
	username: '',
	jobTitle: '',
	password: '',
	role: 'member'
};

/** /admin/users: also without an organisation, then with the platform role. */
export const PlatformAccountSchema = v.object({
	...AccountSchema.entries,
	/** Empty: none. */
	orgId: v.string(),
	isSuperadmin: v.boolean()
});

/**
 * /admin/organizations/<id>: an existing account needs only its address, so
 * the rest may stay empty; the server says when it is needed.
 */
export const OrgMemberSchema = v.object({
	email,
	firstName: text,
	lastName: text,
	username: text,
	jobTitle: text,
	password: v.union([v.literal(''), newPassword], 'validation.passwordMin'),
	role: teamRole
});

export const InviteSchema = v.object({ email, role: teamRole });

export const JoinLinkSchema = v.object({
	label: v.pipe(text, v.maxLength(80, 'validation.tooLong')),
	role: teamRole,
	/** 0: never ends. */
	expiresInDays: v.number(),
	/** 0: unlimited. */
	maxUses: v.number()
});

export const ResetPasswordSchema = v.object({ password: newPassword });
