import { redirect } from '@sveltejs/kit';
import { listPendingInvites } from '#lib/calls/accounts.js';
import type { PageLoad } from './$types';

/** An account without any organisation (docu/feat/collaboration O8). */
export const load: PageLoad = async ({ parent }) => {
	const { currentUser } = await parent();
	if (currentUser?.orgId) redirect(302, '/');
	return { invites: await listPendingInvites() };
};
