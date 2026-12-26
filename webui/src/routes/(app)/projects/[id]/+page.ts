import { loadProjectBookings } from '#lib/calls/master-data.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ params }) => ({
	bookings: await loadProjectBookings(params.id, 20)
});
