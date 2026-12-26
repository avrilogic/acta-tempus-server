import { apiKeyOptions, listApiKeys } from '#lib/calls/agents.js';
import type { PageLoad } from './$types';

/** The person's API keys for agents (specs/013 US1). */
export const load: PageLoad = async () => {
	const [keys, options] = await Promise.all([listApiKeys(), apiKeyOptions()]);
	return { keys, ...options };
};
