import { error } from '@sveltejs/kit';
import { can } from '#lib/permissions.js';
import type { LayoutLoad } from './$types';

export const load: LayoutLoad = async ({ parent }) => {
	const { currentUser, organization } = await parent();
	if (!currentUser || !organization || !can(currentUser, 'settings:read')) {
		error(403, 'Nur Admins können Einstellungen verwalten');
	}
	return { organization };
};
