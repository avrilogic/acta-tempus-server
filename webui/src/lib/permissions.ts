/** Organisation role. Platform admin is a separate flag (`isSuperadmin`). */
export type Role = 'orgadmin' | 'member' | 'solo';

export type Ability =
	// Time Entries
	| 'entries:read:own'
	| 'entries:read:all'
	| 'entries:create'
	| 'entries:edit:own'
	| 'entries:edit:any'
	| 'entries:delete:own'
	| 'entries:delete:any'
	// Projects & Customers
	| 'projects:read'
	| 'projects:manage'
	| 'customers:read'
	| 'customers:manage'
	// Team
	| 'users:read'
	| 'users:manage'
	// Org Settings
	| 'settings:read'
	| 'settings:manage'
	| 'activities:manage'
	// Export
	| 'export:kostenkontrolle'
	// Attendance
	| 'attendance:read:own'
	| 'attendance:read:all'
	| 'attendance:manage:own'
	| 'attendance:manage:all'
	// Absences & Holidays
	| 'absences:read:own'
	| 'absences:read:all'
	| 'absences:manage:own'
	| 'absences:manage:all'
	| 'holidays:manage'
	// Leave (specs/010): decide requests; entitlements, overrides, adjustments
	| 'leave:approve'
	| 'leave:manage:all'
	| 'leave:manage:own'
	// Platform Admin
	| 'admin:access'
	| 'admin:orgs:manage'
	| 'admin:users:manage';

type PermissionUser = {
	role: string;
	accountKind?: string;
	/** `null`: no organisation, so no organisation abilities. */
	orgId?: string | null;
	isSuperadmin?: boolean;
};

const memberAbilities: Ability[] = [
	'entries:read:own',
	'entries:create',
	'entries:edit:own',
	'entries:delete:own',
	'projects:read',
	'customers:read',
	'users:read',
	'attendance:read:own',
	'attendance:manage:own',
	'absences:read:own',
	'absences:manage:own'
];

const soloAbilities: Ability[] = [
	'entries:read:own',
	'entries:create',
	'entries:edit:own',
	'entries:delete:own',
	'projects:read',
	'projects:manage',
	'customers:read',
	'customers:manage',
	'settings:read',
	'settings:manage',
	'activities:manage',
	'attendance:read:own',
	'attendance:manage:own',
	'absences:read:own',
	'absences:manage:own',
	// A personal organisation's owner keeps its leave account and special days.
	'leave:manage:own',
	'holidays:manage'
];

const orgadminAbilities: Ability[] = [
	...memberAbilities,
	'entries:read:all',
	'entries:edit:any',
	'entries:delete:any',
	'projects:manage',
	'customers:manage',
	'users:manage',
	'settings:read',
	'settings:manage',
	'activities:manage',
	'export:kostenkontrolle',
	'attendance:read:all',
	'attendance:manage:all',
	'absences:read:all',
	'absences:manage:all',
	'holidays:manage',
	'leave:approve',
	'leave:manage:all'
];

const ROLE_ABILITIES: Record<Role, Ability[]> = {
	member: memberAbilities,
	solo: soloAbilities,
	orgadmin: orgadminAbilities
};

const platformAbilities: Ability[] = ['admin:access', 'admin:orgs:manage', 'admin:users:manage'];

export function isSolo(user: { accountKind?: string }): boolean {
	return user.accountKind === 'solo';
}

export function isTeam(user: { accountKind?: string }): boolean {
	return user.accountKind !== 'solo';
}

/**
 * The union of the organisation role's abilities and, for platform admins, the
 * platform abilities (docu/feat/multi-role). Organisation abilities need an
 * organisation: an account with `orgId === null` gets none of them.
 */
export function can(user: PermissionUser, ability: Ability): boolean {
	if (user.isSuperadmin && platformAbilities.includes(ability)) return true;
	if (user.orgId === null) return false;
	const abilities = user.accountKind === 'solo' ? soloAbilities : ROLE_ABILITIES[user.role as Role];
	return (abilities ?? []).includes(ability);
}

/** A platform admin without an organisation: sees only the admin area. */
export function isPlatformOnly(user: { orgId?: string | null; isSuperadmin?: boolean }): boolean {
	return Boolean(user.isSuperadmin) && !user.orgId;
}

/** Every role of an account, for display: organisation role first. */
export function rolesOf(user: {
	role: string;
	orgId?: string | null;
	isSuperadmin?: boolean;
}): ('superadmin' | Role)[] {
	const roles: ('superadmin' | Role)[] = [];
	if (user.isSuperadmin) roles.push('superadmin');
	if (user.orgId) roles.unshift(user.role as Role);
	return roles;
}
