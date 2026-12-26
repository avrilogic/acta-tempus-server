import { summarize } from '#lib/calls/entries.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async () => {
	const today = new Date();
	const from = new Date(today.getFullYear(), today.getMonth(), 1);
	const to = new Date(today.getFullYear(), today.getMonth() + 1, 1);
	const { rows } = await summarize({ by: ['day'], mine: true, from, to });
	return { today, monthSec: rows.reduce((sum, r) => sum + r.durationSec, 0) };
};
