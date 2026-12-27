import { getArrival } from '#lib/calls/providers.js';
import type { PageLoad } from './$types';

/** Somebody came back from a provider and is not known here yet (specs/020 FR-004). */
export const load: PageLoad = async () => ({ arrival: await getArrival() });
