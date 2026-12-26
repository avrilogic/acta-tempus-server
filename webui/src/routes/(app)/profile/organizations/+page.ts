import { listPendingInvites } from '#lib/calls/accounts.js';
import { signUpStatus } from '#lib/calls/sign-up.js';
import type { PageLoad } from './$types';

/** The account's open invitations; its organisations are in the frame (docu/feat/collaboration O1, O6, I1). */
export const load: PageLoad = async () => {
	const [invites, status] = await Promise.all([listPendingInvites(), signUpStatus()]);
	return { invites, mayCreate: !status.byInvitationOnly };
};
