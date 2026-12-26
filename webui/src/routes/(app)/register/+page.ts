import { redirect } from '@sveltejs/kit';
import { getInvite } from '#lib/calls/accounts.js';
import { byInvitationOnly } from '#lib/calls/sign-up.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ parent, url }) => {
	const token = url.searchParams.get('invite');
	const [{ currentUser }, invitationOnly, invite] = await Promise.all([
		parent(),
		byInvitationOnly(),
		token ? getInvite(token) : null
	]);
	if (currentUser) redirect(302, '/');
	// An unusable invitation must not silently turn into a normal sign-up.
	const usable = token && invite?.state === 'open' && invite.org;
	return {
		invite: usable ? { token, orgName: usable.name, role: invite.role, email: invite.email } : null,
		inviteError: invite && !usable ? invite.state : null,
		// Without an invitation, an invitation-only platform shows a notice instead (P5).
		closed: !usable && (invitationOnly || invite !== null)
	};
};
