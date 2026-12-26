import { redirect } from '@sveltejs/kit';
import { loadHolidayRegions } from '#lib/calls/holidays.js';
import { loadSpecialDays } from '#lib/calls/worktime.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ parent }) => {
	// A personal organisation has these settings in the profile.
	if ((await parent()).organization.kind === 'personal') redirect(302, '/profile');
	const [special, holidays] = await Promise.all([loadSpecialDays(), loadHolidayRegions()]);
	return { holidays, ...special };
};
