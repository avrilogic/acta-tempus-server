import { loadHistory } from '#lib/calls/attendance.js';
import { can } from '#lib/permissions.js';
import type { PageLoad } from './$types';

const DAYS = 60;

export const load: PageLoad = async ({ url, parent }) => {
	const now = new Date();
	const from = new Date(now.getFullYear(), now.getMonth(), now.getDate() - DAYS);
	const asked = url.searchParams.get('user');
	const [{ currentUser, users }, own] = await Promise.all([
		parent(),
		asked ? null : loadHistory(from, now)
	]);
	const members = users.filter((u) => u.isMember);
	// Admins see the days of a member, everybody else only the own (specs/012 R13).
	const viewed =
		currentUser && asked !== currentUser.id && can(currentUser, 'attendance:read:all')
			? members.find((u) => u.id === asked)
			: undefined;
	return { days: own ?? (await loadHistory(from, now, viewed?.id)), viewed, members };
};
