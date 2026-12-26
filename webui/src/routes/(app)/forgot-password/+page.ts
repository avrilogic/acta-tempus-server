import { redirect } from '@sveltejs/kit';
import { signUpStatus } from '#lib/calls/sign-up.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ parent }) => {
	const [{ currentUser }, { sendsMail }] = await Promise.all([parent(), signUpStatus()]);
	if (currentUser) redirect(302, '/profile');
	// Without a mail server only the people who run the organisation can help.
	if (!sendsMail) redirect(302, '/login');
};
