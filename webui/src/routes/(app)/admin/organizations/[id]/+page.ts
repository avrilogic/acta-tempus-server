import { getOrg } from '#lib/calls/admin.js';
import type { PageLoad } from './$types';

export const load: PageLoad = ({ params }) => getOrg(params.id);
