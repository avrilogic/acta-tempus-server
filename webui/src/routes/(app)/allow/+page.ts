import { errorMessage } from '#lib/api.js';
import { apiKeyOptions, askProgram, programAsk } from '#lib/calls/agents.js';
import { i18n } from '#lib/i18n/index.js';
import type { PageLoad } from './$types';

/** A program led somebody here to be connected (specs/024). */
export const load: PageLoad = async ({ url, parent }) => {
	const { currentUser } = await parent();
	const ask = programAsk(url.searchParams);
	if (!currentUser) return { ask, program: null, problem: '', organisations: [] };
	const { organisations, mcpEnabled } = await apiKeyOptions();
	if (!mcpEnabled) {
		return { ask, program: null, problem: i18n.t('allow.platformOff'), organisations };
	}
	try {
		return { ask, program: await askProgram(ask), problem: '', organisations };
	} catch (err) {
		// Why it may not ask; nobody is led back to an address in doubt.
		const problem = errorMessage(err, i18n.t('apiKeys.failed'));
		return { ask, program: null, problem, organisations };
	}
};
