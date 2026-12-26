import { listPendingInvites } from '#lib/calls/accounts.js';
import type { PageLoad } from './$types';

/** The account's open invitations; its organisations are in the frame (docu/feat/collaboration O1, O6, I1). */
export const load: PageLoad = async () => ({ invites: await listPendingInvites() });
