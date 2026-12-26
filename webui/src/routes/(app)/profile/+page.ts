import { loadHolidayRegions } from '#lib/calls/holidays.js';
import { loadOwnContracts, loadSpecialDays } from '#lib/calls/worktime.js';
import { can, isSolo } from '#lib/permissions.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ parent }) => {
	const { currentUser, organization } = await parent();
	const profile = currentUser!;
	// A personal organisation has no work-time settings page: the profile keeps
	// its special days and holiday regions (specs/010).
	const personal = isSolo(profile) && can(profile, 'holidays:manage');
	const [contracts, special, holidayRegions] = await Promise.all([
		organization ? loadOwnContracts() : null,
		organization && personal ? loadSpecialDays() : null,
		organization && personal ? loadHolidayRegions() : null
	]);
	return { profile, contracts, specialDays: special?.specialDays ?? [], holidayRegions };
};
