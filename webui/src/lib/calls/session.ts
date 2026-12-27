import { people, session } from '#lib/api.js';
import {
	AccountKind,
	Locale,
	OrgKind,
	Role,
	type Membership as PbMembership
} from '#lib/gen/acta/accounts/v1/accounts_pb.js';
import {
	UploadBlock,
	type Organization as PbOrganization,
	type UploadPolicy as PbUploadPolicy
} from '#lib/gen/acta/accounts/v1/organization_pb.js';
import type { Person } from '#lib/gen/acta/accounts/v1/people_pb.js';
import type {
	CurrentUser as PbCurrentUser,
	Me as PbMe
} from '#lib/gen/acta/accounts/v1/session_pb.js';
import type { CurrentUser, Membership, Organization, UploadPolicy, User } from '#lib/types.js';
import { ms, word } from './wire.js';

export interface Me {
	currentUser: CurrentUser;
	organization: Organization | null;
	uploads: UploadPolicy | null;
	memberships: Membership[];
	unreadNotifications: number;
	needsOnboarding: boolean;
	openAgentReports: number;
	personReportsEnabled: boolean;
	/** The organisations are at `<slug>.<host>`, not at `/enter/<slug>`. */
	orgHosts: boolean;
	/** Without one, only a provider opens the account. */
	hasPassword: boolean;
	/** The provider of this organisation opened the session: it opens nothing else. */
	onlyThisOrg: boolean;
	/** The active organisation, while it wants a visit to its provider first. */
	closedOrg: { name: string; slug: string } | null;
}

/** What an organisation shows at its address before the sign-in. */
export interface Door {
	name: string;
	color: string;
	/** Address of the picture. */
	logo: string | null;
	/** The name of its own sign-in provider; empty: it has none. */
	provider: string;
	/** It opens only that way. */
	providerRequired: boolean;
}

function toCurrentUser(u: PbCurrentUser): CurrentUser {
	return {
		id: u.id,
		email: u.email,
		username: u.username,
		firstName: u.firstName,
		lastName: u.lastName,
		role: word(Role, u.role) ?? 'member',
		isSuperadmin: u.isSuperadmin,
		accountKind: word(AccountKind, u.accountKind) ?? 'team',
		orgId: u.orgId ?? null,
		initials: u.initials,
		color: u.color,
		jobTitle: u.jobTitle,
		locale: word(Locale, u.locale)
	};
}

export function toOrganization(o: PbOrganization): Organization {
	return {
		id: o.id,
		name: o.name,
		slug: o.slug,
		kind: word(OrgKind, o.kind) ?? 'team',
		weeklyHoursTarget: o.weeklyHoursTarget,
		workDays: o.workDays,
		logoPath: o.logoPath ?? null,
		primaryColor: o.primaryColor,
		secondaryColor: o.secondaryColor,
		screenshotsEnabled: o.screenshotsEnabled,
		defaultLocale: word(Locale, o.defaultLocale) ?? 'de',
		leaveApproval: o.leaveApproval,
		leaveCarryoverUntil: o.leaveCarryoverUntil,
		defaultLeaveDays: o.defaultLeaveDays ?? null,
		agentAccess: o.agentAccess,
		agentWriteWindowMax: o.agentWriteWindowMax,
		createdAt: ms(o.createdAt)
	};
}

export function toUploadPolicy(p: PbUploadPolicy): UploadPolicy {
	return {
		enabled: p.enabled,
		reason: word(UploadBlock, p.reason),
		maxFileBytes: p.maxFileBytes,
		quotaBytes: p.quotaBytes,
		usedBytes: p.usedBytes
	};
}

export function toMembership(m: PbMembership): Membership {
	return {
		orgId: m.orgId,
		name: m.name,
		slug: m.slug,
		kind: word(OrgKind, m.kind) ?? 'team',
		primaryColor: m.primaryColor,
		role: word(Role, m.role) ?? 'member',
		joinedAt: ms(m.joinedAt)
	};
}

export function toMe(me: PbMe): Me {
	return {
		currentUser: toCurrentUser(me.currentUser!),
		organization: me.organization ? toOrganization(me.organization) : null,
		uploads: me.uploads ? toUploadPolicy(me.uploads) : null,
		memberships: me.memberships.map(toMembership),
		unreadNotifications: me.unreadNotifications,
		needsOnboarding: me.needsOnboarding,
		openAgentReports: me.openAgentReports,
		personReportsEnabled: me.personReportsEnabled,
		orgHosts: me.orgHosts,
		hasPassword: me.hasPassword,
		onlyThisOrg: me.onlyThisOrg,
		closedOrg: me.closedOrg ? { name: me.closedOrg.name, slug: me.closedOrg.slug } : null
	};
}

export function toUser(p: Person): User {
	return {
		id: p.id,
		email: p.email,
		username: p.username,
		firstName: p.firstName,
		lastName: p.lastName,
		role: word(Role, p.role) ?? 'member',
		isSuperadmin: p.isSuperadmin,
		accountKind: word(AccountKind, p.accountKind) ?? 'team',
		initials: p.initials,
		color: p.color,
		jobTitle: p.jobTitle,
		isMember: p.isMember
	};
}

/** Opens a session; the server sets its cookie. */
export async function signIn(email: string, password: string): Promise<Me> {
	return toMe((await session.signIn({ email, password })).me!);
}

/** Mails a code for a new password; an address without an account gets the same answer. */
export async function requestPasswordCode(email: string): Promise<void> {
	await session.requestPasswordCode({ email });
}

/** Ends every session of the account. */
export async function setPasswordByCode(change: {
	email: string;
	code: string;
	password: string;
}): Promise<void> {
	await session.setPasswordByCode(change);
}

export async function signOut(): Promise<void> {
	await session.signOut({});
}

export async function loadMe(): Promise<Me> {
	return toMe((await session.me({})).me!);
}

/** `null` for an unknown address, and for a personal space. */
export async function getDoor(slug: string): Promise<Door | null> {
	const { door } = await session.getDoor({ slug });
	if (!door) return null;
	const { name, color, hasLogo, provider, providerRequired } = door;
	const logo = hasLogo ? `/api/org/logo/${encodeURIComponent(slug)}` : null;
	return { name, color, logo, provider, providerRequired };
}

/** The people of the active organisation, who have left it but have bookings included. */
export async function listPeople(): Promise<User[]> {
	return (await people.listPeople({})).people.map(toUser);
}
