import { loadHolidayRegions } from '#lib/calls/holidays.js';
import { listWays } from '#lib/calls/providers.js';
import { loadOwnContracts, loadSpecialDays } from '#lib/calls/worktime.js';
import { can, isSolo } from '#lib/permissions.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ parent }) => {
	const { currentUser, organization, me } = await parent();
	const profile = currentUser!;
	// A personal organisation has no work-time settings page: the profile keeps
	// its special days and holiday regions (specs/010).
	const personal = isSolo(profile) && can(profile, 'holidays:manage');
	const [contracts, special, holidayRegions, ways] = await Promise.all([
		organization ? loadOwnContracts() : null,
		organization && personal ? loadSpecialDays() : null,
		organization && personal ? loadHolidayRegions() : null,
		// The session of a provider opens its organisation, not the account.
		me?.onlyThisOrg ? null : listWays()
	]);
	return { profile, contracts, specialDays: special?.specialDays ?? [], holidayRegions, ways };
};
