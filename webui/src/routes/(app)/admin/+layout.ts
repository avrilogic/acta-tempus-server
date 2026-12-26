import { error } from '@sveltejs/kit';
import { can } from '#lib/permissions.js';
import type { LayoutLoad } from './$types';

export const load: LayoutLoad = async ({ parent }) => {
	const { currentUser } = await parent();
	if (!currentUser || !can(currentUser, 'admin:access')) error(403, 'Superadmin access required');
};
