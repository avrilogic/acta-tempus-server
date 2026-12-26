import { redirect } from '@sveltejs/kit';
import { isSolo } from '#lib/permissions.js';
import type { PageLoad } from './$types';

// A solo workspace has no general settings; its area starts with activities.
export const load: PageLoad = async ({ parent }) => {
	const { currentUser } = await parent();
	if (currentUser && isSolo(currentUser)) redirect(302, '/settings/activities');
};
