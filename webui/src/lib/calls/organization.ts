import { ConnectError } from '@connectrpc/connect';
import { org, organization, people } from '#lib/api.js';
import { Locale, Role } from '#lib/gen/acta/accounts/v1/accounts_pb.js';
import { InviteStatus as PbInviteStatus } from '#lib/gen/acta/accounts/v1/invites_pb.js';
import type { Invite as PbInvite, Seats as PbSeats } from '#lib/gen/acta/accounts/v1/people_pb.js';
import type { Organization, Role as RoleWord, User } from '#lib/types.js';
import { toUser } from './session.js';
import { msOrNull, valueOf, word } from './wire.js';

export async function updateGeneral(
	change: Pick<Organization, 'name' | 'slug' | 'defaultLocale' | 'screenshotsEnabled'>
): Promise<void> {
	await organization.updateGeneral({
		...change,
		defaultLocale: valueOf(Locale, change.defaultLocale)
	});
}

export async function updateBranding(
	change: Pick<Organization, 'primaryColor' | 'secondaryColor'>
): Promise<void> {
	await organization.updateBranding(change);
}

/** Switching it off stops every key at its next call (specs/013). */
export async function updateAgentAccess(
	change: Pick<Organization, 'agentAccess' | 'agentWriteWindowMax'>
): Promise<void> {
	await organization.updateAgentAccess(change);
}

export async function uploadLogo(file: File): Promise<void> {
	const body = new FormData();
	body.append('file', file);
	const res = await fetch('/api/org/logo', { method: 'POST', body });
	if (res.ok) return;
	const { message } = (await res.json().catch(() => ({}))) as { message?: string };
	throw new ConnectError(message ?? '');
}

export async function deleteLogo(): Promise<void> {
	await org.deleteLogo({});
}

// ── The members page of an org admin ────────────────────────────────────────

export interface Member extends User {
	/** Also a member elsewhere: password and account stay with the person. */
	sharedAccount: boolean;
}

/** An e-mail invitation (`email` set) or a join link. */
export interface Invite {
	id: string;
	token: string;
	email: string | null;
	role: RoleWord;
	label: string;
	status: 'pending' | 'accepted' | 'declined' | 'revoked' | 'expired' | 'used-up';
	/** `null`: unlimited. */
	maxUses: number | null;
	useCount: number;
	/** `null`: never. */
	expiresAt: number | null;
}

function toInvite(i: PbInvite): Invite {
	return {
		id: i.id,
		token: i.token,
		email: i.email ?? null,
		role: word(Role, i.role) ?? 'member',
		label: i.label,
		status: (word(PbInviteStatus, i.status)?.replace('_', '-') ?? 'revoked') as Invite['status'],
		maxUses: i.maxUses ?? null,
		useCount: i.useCount,
		expiresAt: msOrNull(i.expiresAt)
	};
}

/** An open e-mail invitation takes a seat too. */
export interface Seats {
	/** `null`: unlimited. */
	limit: number | null;
	taken: number;
}

export function toSeats(s: PbSeats | undefined): Seats {
	return { limit: s?.limit ?? null, taken: s?.taken ?? 0 };
}

/** The members, the pending e-mail invitations and the join links. */
export async function listMembers(): Promise<{
	members: Member[];
	invites: Invite[];
	links: Invite[];
	seats: Seats;
	/** Where the seats are managed, if the operator has named an address. */
	seatsUrl: string | null;
}> {
	const res = await people.listMembers({});
	return {
		members: res.members.map((m) => ({ ...toUser(m.person!), sharedAccount: m.sharedAccount })),
		invites: res.invites.map(toInvite),
		links: res.links.map(toInvite),
		seats: toSeats(res.seats),
		seatsUrl: res.seatsUrl ?? null
	};
}

export interface NewAccount {
	email: string;
	username: string;
	firstName: string;
	lastName: string;
	jobTitle: string;
	password: string;
	role: RoleWord;
}

/** Makes an account in this organisation, for people without access to their e-mail. */
export async function createMember(account: NewAccount): Promise<void> {
	await people.createMember({ ...account, role: valueOf(Role, account.role) });
}

export async function inviteMember(email: string, role: RoleWord): Promise<Invite> {
	return toInvite((await people.inviteMember({ email, role: valueOf(Role, role) })).invite!);
}

/** 0 days: never ends; 0 uses: unlimited. */
export async function createJoinLink(link: {
	role: RoleWord;
	label: string;
	expiresInDays: number;
	maxUses: number;
}): Promise<Invite> {
	return toInvite((await people.createLink({ ...link, role: valueOf(Role, link.role) })).link!);
}

/** Withdraws an invitation or a join link. */
export async function revokeInvite(id: string): Promise<void> {
	await people.revokeInvite({ id });
}

/** Signs the person out everywhere. */
export async function resetPassword(userId: string, password: string): Promise<void> {
	await people.resetPassword({ userId, password });
}

export async function setMemberRole(userId: string, role: RoleWord): Promise<void> {
	await people.setMemberRole({ userId, role: valueOf(Role, role) });
}

/** Ends the membership; the account and its bookings stay. */
export async function removeMember(userId: string): Promise<void> {
	await people.removeMember({ userId });
}
