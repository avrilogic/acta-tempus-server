import { redirect } from '@sveltejs/kit';
import { resolve } from '$app/paths';
import { summarize } from '#lib/calls/entries.js';
import { shiftDays, startOfDay } from '#lib/datetime.js';
import { isSolo } from '#lib/permissions.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ parent }) => {
	const { currentUser } = await parent();
	if (currentUser && isSolo(currentUser)) redirect(302, resolve('/(app)'));

	// The last 90 days, today included.
	const from = shiftDays(+startOfDay(Date.now()), -89);
	const { rows } = await summarize({ by: ['person'], from });
	return { spentByUser: Object.fromEntries(rows.map((r) => [r.userId, r.durationSec])) };
};
