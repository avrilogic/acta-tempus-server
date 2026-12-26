import { error } from '@sveltejs/kit';
import { listMembers } from '#lib/calls/organization.js';
import { loadMemberWorktimes } from '#lib/calls/worktime.js';
import { isSolo } from '#lib/permissions.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ parent }) => {
	const { currentUser } = await parent();
	if (currentUser && isSolo(currentUser)) {
		error(403, 'Solo-Konten haben keine Mitgliederverwaltung.');
	}
	const [{ members, invites, links }, worktimes] = await Promise.all([
		listMembers(),
		loadMemberWorktimes()
	]);
	return {
		members: members.map((m) => ({ ...m, worktime: worktimes.get(m.id) ?? null })),
		invites,
		links
	};
};
