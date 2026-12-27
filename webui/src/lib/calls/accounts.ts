import { accounts, invites, profile } from '#lib/api.js';
import { Locale, Role } from '#lib/gen/acta/accounts/v1/accounts_pb.js';
import { JoinState as PbJoinState } from '#lib/gen/acta/accounts/v1/invites_pb.js';
import type { CurrentUser, Role as RoleWord } from '#lib/types.js';
import { valueOf, word } from './wire.js';

/** Also sets the language cookie of this browser. */
export async function updateProfile(
	change: Pick<CurrentUser, 'firstName' | 'lastName' | 'jobTitle' | 'initials' | 'color' | 'locale'>
): Promise<void> {
	await profile.updateProfile({ ...change, locale: valueOf(Locale, change.locale) });
}

/** Ends the account's other sessions. */
export async function changePassword(change: {
	currentPassword: string;
	newPassword: string;
	confirmPassword: string;
}): Promise<void> {
	await profile.changePassword(change);
}

/** An organisation as the deletion of an account names it. */
export type DeletionOrg = { id: string; name: string; personal: boolean };

/** What goes with the account, what stays, and what stands in the way (specs/026). */
export type Farewell = {
	deleted: DeletionOrg[];
	kept: DeletionOrg[];
	blocked: DeletionOrg[];
	lastSuperadmin: boolean;
	running: boolean;
};

export async function previewDeletion(): Promise<Farewell> {
	const { deleted, kept, blocked, lastSuperadmin, running } = await profile.previewDeletion({});
	const places = (list: DeletionOrg[]) =>
		list.map(({ id, name, personal }) => ({ id, name, personal }));
	return {
		deleted: places(deleted),
		kept: places(kept),
		blocked: places(blocked),
		lastSuperadmin,
		running
	};
}

/** Deletes the account for good; refused when `seen` is no longer what goes along. */
export async function deleteAccount(password: string, seen: Farewell): Promise<void> {
	await profile.deleteAccount({ password, deletedOrgIds: seen.deleted.map((o) => o.id) });
}

/** Makes another organisation the active one; refused while a timer or the clock runs. */
export async function switchOrg(orgId: string): Promise<void> {
	await accounts.switchOrg({ orgId });
}

export async function leaveOrg(orgId: string): Promise<void> {
	await accounts.leaveOrg({ orgId });
}

/** What the page of an invitation or a join link can offer. */
export type JoinState =
	| 'open'
	| 'member'
	| 'not-found'
	| 'wrong-email'
	| 'accepted'
	| 'declined'
	| 'revoked'
	| 'expired'
	| 'used-up'
	| 'full';

export interface JoinInvite {
	state: JoinState;
	/** `null`: there is no such invitation. */
	org: { name: string; color: string } | null;
	role: RoleWord;
	inviter: string | null;
	/** Of an e-mail invitation; a join link has neither. */
	email: string | null;
	inviteId: string | null;
}

export async function getInvite(token: string): Promise<JoinInvite> {
	const i = await invites.getInvite({ token });
	return {
		state: (word(PbJoinState, i.state)?.replace('_', '-') ?? 'not-found') as JoinState,
		org: i.orgName ? { name: i.orgName, color: i.orgColor } : null,
		role: word(Role, i.role) ?? 'member',
		inviter: i.inviter ?? null,
		email: i.email ?? null,
		inviteId: i.inviteId ?? null
	};
}

/** Joins and makes the organisation the active one; a refusal's message is a `JoinState`. */
export async function acceptInvite(token: string): Promise<void> {
	await invites.accept({ token });
}

export async function declineInvite(id: string): Promise<void> {
	await invites.decline({ id });
}

export interface PendingInvite {
	id: string;
	token: string;
	role: RoleWord;
	orgName: string;
}

/** The open e-mail invitations for the account's address. */
export async function listPendingInvites(): Promise<PendingInvite[]> {
	return (await invites.listPending({})).invites.map((i) => ({
		id: i.id,
		token: i.token,
		role: word(Role, i.role) ?? 'member',
		orgName: i.orgName
	}));
}
