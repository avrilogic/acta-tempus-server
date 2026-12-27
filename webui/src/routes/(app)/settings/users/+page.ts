import { error } from '@sveltejs/kit';
import { listMembers } from '#lib/calls/organization.js';
import { loadMemberWorktimes } from '#lib/calls/worktime.js';
import { i18n } from '#lib/i18n/index.js';
import { isSolo } from '#lib/permissions.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ parent }) => {
	const { currentUser } = await parent();
	if (currentUser && isSolo(currentUser)) {
		error(403, i18n.t('members.notSolo'));
	}
	const [{ members, ...rest }, worktimes] = await Promise.all([
		listMembers(),
		loadMemberWorktimes()
	]);
	return {
		members: members.map((m) => ({ ...m, worktime: worktimes.get(m.id) ?? null })),
		...rest
	};
};
