import { getInvite } from '#lib/calls/accounts.js';
import type { PageLoad } from './$types';

/** Join page of an invitation or join link (docu/feat/collaboration I4–I6). */
export const load: PageLoad = async ({ params, parent }) => {
	const [{ currentUser }, invite] = await Promise.all([parent(), getInvite(params.token)]);
	return {
		...invite,
		user: currentUser && {
			name: `${currentUser.firstName} ${currentUser.lastName}`,
			email: currentUser.email
		}
	};
};
