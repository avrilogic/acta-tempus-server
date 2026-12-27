import { error } from '@sveltejs/kit';
import { i18n } from '#lib/i18n/index.js';
import { can } from '#lib/permissions.js';
import type { LayoutLoad } from './$types';

export const load: LayoutLoad = async ({ parent }) => {
	const { currentUser, organization } = await parent();
	if (!currentUser || !organization || !can(currentUser, 'settings:read')) {
		error(403, i18n.t('settings.adminsOnly'));
	}
	return { organization };
};
