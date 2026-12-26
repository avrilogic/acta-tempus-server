import { listOrgs } from '#lib/calls/admin.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async () => ({ orgs: await listOrgs() });
