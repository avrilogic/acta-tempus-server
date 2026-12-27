import { admin } from '#lib/api.js';
import { OrgKind, Role } from '#lib/gen/acta/accounts/v1/accounts_pb.js';
import {
	Registration,
	type AdminOrg as PbAdminOrg,
	type AdminUser as PbAdminUser
} from '#lib/gen/acta/accounts/v1/admin_pb.js';
import type { PlatformSettings } from '#lib/schemas/platform.js';
import type { OrgKind as OrgKindWord, Role as RoleWord, UploadPolicy, User } from '#lib/types.js';
import { toSeats, type NewAccount, type Seats } from './organization.js';
import { toUploadPolicy, toUser } from './session.js';
import { msOrNull, valueOf, word } from './wire.js';

export interface AdminOrg {
	id: string;
	name: string;
	slug: string;
	kind: OrgKindWord;
	memberCount: number;
	/** `null`: the platform's switch counts. */
	uploadsEnabled: boolean | null;
	/** A number of its own; `null`: the platform's counts, 0: unlimited. */
	seats: number | null;
}

export interface AdminUser {
	id: string;
	email: string;
	username: string;
	firstName: string;
	lastName: string;
	isSuperadmin: boolean;
	/** The active organisation. */
	orgId: string | null;
	initials: string;
	color: string;
	memberships: { orgId: string; role: RoleWord }[];
	/** A timer or the Stempeluhr runs; locking does not stop it. */
	recording: boolean;
	/** Locked since then. */
	disabledAt: number | null;
}

function toAdminOrg(o: PbAdminOrg): AdminOrg {
	return {
		id: o.id,
		name: o.name,
		slug: o.slug,
		kind: word(OrgKind, o.kind) ?? 'team',
		memberCount: o.memberCount,
		uploadsEnabled: o.uploadsEnabled ?? null,
		seats: o.seats ?? null
	};
}

function toAdminUser(u: PbAdminUser): AdminUser {
	return {
		id: u.id,
		email: u.email,
		username: u.username,
		firstName: u.firstName,
		lastName: u.lastName,
		isSuperadmin: u.isSuperadmin,
		orgId: u.orgId ?? null,
		initials: u.initials,
		color: u.color,
		memberships: u.memberships.map((m) => ({
			orgId: m.orgId,
			role: word(Role, m.role) ?? 'member'
		})),
		recording: u.recording,
		disabledAt: msOrNull(u.disabledAt)
	};
}

export async function loadOverview(): Promise<{
	orgs: AdminOrg[];
	totalUsers: number;
	totalEntries: number;
	openReports: number;
}> {
	const { orgs, totalUsers, totalEntries, openReports } = await admin.getOverview({});
	return { orgs: orgs.map(toAdminOrg), totalUsers, totalEntries, openReports };
}

// ── Accounts ────────────────────────────────────────────────────────────────

/** Every account by last name. */
export async function listUsers(): Promise<AdminUser[]> {
	return (await admin.listUsers({})).users.map(toAdminUser);
}

/** Without an organisation (`orgId` empty) the account needs the platform role. */
export async function createUser(
	account: NewAccount & { isSuperadmin: boolean; orgId: string }
): Promise<void> {
	await admin.createUser({ ...account, role: valueOf(Role, account.role) });
}

export async function setSuperadmin(id: string, value: boolean): Promise<void> {
	await admin.setSuperadmin({ id, value });
}

/** Signs the person out everywhere and refuses them until unlocked (specs/017). */
export async function lockUser(id: string): Promise<void> {
	await admin.lockUser({ id });
}

export async function unlockUser(id: string): Promise<void> {
	await admin.unlockUser({ id });
}

/** Refused while the account has bookings. */
export async function deleteUser(id: string): Promise<void> {
	await admin.deleteUser({ id });
}

// ── Organisations ───────────────────────────────────────────────────────────

/** Every organisation by name. */
export async function listOrgs(): Promise<AdminOrg[]> {
	return (await admin.listOrgs({})).orgs.map(toAdminOrg);
}

export async function getOrg(id: string): Promise<{
	org: AdminOrg;
	members: User[];
	uploads: UploadPolicy;
	seats: Seats;
	/** It opens only through its own sign-in provider. */
	providerRequired: boolean;
}> {
	const res = await admin.getOrg({ id });
	return {
		org: toAdminOrg(res.org!),
		members: res.members.map(toUser),
		uploads: toUploadPolicy(res.uploads!),
		seats: toSeats(res.seats),
		providerRequired: res.providerRequired
	};
}

/** A team organisation; an empty slug is made from the name. */
export async function createOrg(name: string, slug: string): Promise<void> {
	await admin.createOrg({ name, slug });
}

export async function updateOrg(id: string, name: string, slug: string): Promise<void> {
	await admin.updateOrg({ id, name, slug });
}

/** With all its data, and the accounts that belonged only to it. */
export async function deleteOrg(id: string): Promise<void> {
	await admin.deleteOrg({ id });
}

/** Adds the account with this address, or makes one when the other fields are filled in. */
export async function addOrgMember(orgId: string, account: NewAccount): Promise<void> {
	await admin.addOrgMember({ ...account, orgId, role: valueOf(Role, account.role) });
}

export async function setOrgMemberRole(
	orgId: string,
	userId: string,
	role: RoleWord
): Promise<void> {
	await admin.setOrgMemberRole({ orgId, userId, role: valueOf(Role, role) });
}

export async function removeOrgMember(orgId: string, userId: string): Promise<void> {
	await admin.removeOrgMember({ orgId, userId });
}

/** `null`: the platform's switch counts. */
export async function setOrgUploads(orgId: string, enabled: boolean | null): Promise<void> {
	await admin.setOrgUploads({ orgId, uploadsEnabled: enabled ?? undefined });
}

/** `null`: the platform's number counts; 0: unlimited. */
export async function setOrgSeats(orgId: string, seats: number | null): Promise<void> {
	await admin.setOrgSeats({ orgId, seats: seats ?? undefined });
}

// ── Settings ────────────────────────────────────────────────────────────────

export async function loadPlatformSettings(): Promise<{
	settings: PlatformSettings;
	/** Documents and screenshots of all organisations. */
	storageBytes: number;
	/** Organisations with an upload switch of their own. */
	overrides: { id: string; name: string; uploads: boolean }[];
}> {
	const res = await admin.getSettings({});
	const s = res.settings!;
	return {
		settings: {
			registration: word(Registration, s.registration) ?? 'invite',
			uploadsEnabled: s.uploadsEnabled,
			uploadMaxMb: s.uploadMaxMb,
			orgQuotaMb: s.orgQuotaMb,
			mcpEnabled: s.mcpEnabled,
			agentReportsEnabled: s.agentReportsEnabled,
			personReportsEnabled: s.personReportsEnabled,
			orgSeats: s.orgSeats
		},
		storageBytes: res.storageBytes,
		overrides: res.overrides.map(({ id, name, uploads }) => ({ id, name, uploads }))
	};
}

export async function updatePlatformSettings(settings: PlatformSettings): Promise<void> {
	await admin.updateSettings({
		settings: { ...settings, registration: valueOf(Registration, settings.registration) }
	});
}
