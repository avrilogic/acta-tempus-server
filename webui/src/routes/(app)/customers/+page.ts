import { summarize } from '#lib/calls/entries.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async () => {
	const { spentByProject } = await summarize({ spent: true });
	return { spentByProject };
};
