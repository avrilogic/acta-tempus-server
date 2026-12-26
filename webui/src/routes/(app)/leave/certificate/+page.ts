import { leaveCertificate } from '#lib/calls/leave.js';
import type { PageLoad } from './$types';

/** `?year` (this year), `?user` (oneself), `?start`: first day of the employment (the last one). */
export const load: PageLoad = async ({ url }) => {
	const asked = (name: string) => url.searchParams.get(name) || undefined;
	return {
		certificate: await leaveCertificate(Number(asked('year')) || new Date().getFullYear(), {
			userId: asked('user'),
			start: asked('start')
		})
	};
};
