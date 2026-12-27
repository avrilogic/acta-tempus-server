import { redirect } from '@sveltejs/kit';
import { errorText } from '#lib/api.js';
import { switchOrg } from '#lib/calls/accounts.js';
import { getDoor } from '#lib/calls/session.js';
import { signUpStatus } from '#lib/calls/sign-up.js';
import { clearFrame } from '#lib/frame.js';
import { safeRedirect } from '#lib/safe-redirect.js';
import type { PageLoad } from './$types';

/**
 * The door of an organisation (specs/020): members go through to `to`, with
 * this organisation active; everybody else gets a page. The sign-in on it runs
 * this again.
 */
export const load: PageLoad = async ({ params, url, parent }) => {
	const { me } = await parent();
	const slug = params.slug.toLowerCase();
	/** Why a member does not get in. */
	let refusal: string | null = null;
	const membership = me?.memberships.find((m) => m.slug === slug);
	/** It is the active one and wants a visit to its provider first. */
	const closed = me?.closedOrg?.slug === slug;
	if (me && membership && !closed) {
		try {
			if (membership.orgId !== me.currentUser.orgId) {
				await switchOrg(membership.orgId);
				clearFrame();
			}
		} catch (err) {
			refusal = errorText(err); // a running timer, mostly
		}
		if (!refusal) redirect(302, safeRedirect(url.searchParams.get('to')) ?? '/');
	}
	const [door, status] = await Promise.all([getDoor(slug), signUpStatus()]);
	return { door, status, refusal, closed };
};
