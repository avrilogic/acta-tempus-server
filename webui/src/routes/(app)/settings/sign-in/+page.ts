import { redirect } from '@sveltejs/kit';
import { getOrgProvider } from '#lib/calls/providers.js';
import { isSolo } from '#lib/permissions.js';
import type { PageLoad } from './$types';

/** The sign-in provider of the organisation (specs/020 US3); a personal space has none. */
export const load: PageLoad = async ({ parent }) => {
	const { currentUser } = await parent();
	if (currentUser && isSolo(currentUser)) redirect(302, '/settings/activities');
	return { page: await getOrgProvider() };
};
