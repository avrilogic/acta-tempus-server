import { summarize } from '#lib/calls/entries.js';
import { shiftDays, startOfDay } from '#lib/datetime.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async () => {
	const { rows, spentByProject } = await summarize({
		by: ['project'],
		// The last 90 days, today included.
		from: shiftDays(+startOfDay(Date.now()), -89),
		spent: true
	});
	return {
		bookings: Object.fromEntries(rows.map((r) => [r.projectId, r.count])),
		spentByProject
	};
};
