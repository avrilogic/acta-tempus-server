import { redirect } from '@sveltejs/kit';
import { getInvite } from '#lib/calls/accounts.js';
import { getArrival } from '#lib/calls/providers.js';
import { signUpStatus } from '#lib/calls/sign-up.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ parent, url }) => {
	const token = url.searchParams.get('invite');
	const [{ currentUser }, status, found, arrival] = await Promise.all([
		parent(),
		signUpStatus(),
		token ? getInvite(token) : null,
		url.searchParams.has('arrived') ? getArrival() : null
	]);
	// Whoever came back from a provider may want an account beside the one signed in.
	if (currentUser && !arrival) redirect(302, '/');
	// The provider of an organisation leads into that one, whatever else there is.
	const invite = arrival?.orgName ? null : found;
	// An unusable invitation must not silently turn into a normal sign-up.
	const usable = token && invite?.state === 'open' && invite.org;
	return {
		status,
		arrival,
		invite: usable ? { token, orgName: usable.name, role: invite.role, email: invite.email } : null,
		inviteError: invite && !usable ? invite.state : null,
		// Without an invitation, an invitation-only platform shows a notice instead (P5).
		closed: !arrival?.orgName && !usable && (status.byInvitationOnly || invite !== null)
	};
};
