import { listOrgs, listUsers } from '#lib/calls/admin.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async () => {
	const [users, orgs] = await Promise.all([listUsers(), listOrgs()]);
	return { users, orgs };
};
