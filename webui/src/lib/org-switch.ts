import { goto } from '$app/navigation';
import { toast } from 'svelte-sonner';
import { errorMessage } from './api.js';
import { switchOrg } from './calls/accounts.js';
import { clearFrame } from './frame.js';
import { i18n } from './i18n/index.js';
import { refreshAll } from './refresh.svelte.js';

/**
 * Another organisation is active now: leaves the open page, whose data belongs
 * to the old one, and loads everything for the new one. `to` is a path of this app.
 */
export async function openOrganization(to = '/'): Promise<void> {
	clearFrame();
	// eslint-disable-next-line svelte/no-navigation-without-resolve -- internal paths only
	await goto(to);
	await refreshAll();
}

/**
 * Switches the active organisation and reloads everything for it. Refused
 * while a timer runs or the account is clocked in (plan E3) — the server's
 * message is shown as a toast. Returns whether the switch happened.
 */
export async function switchOrganization(orgId: string, to = '/'): Promise<boolean> {
	try {
		await switchOrg(orgId);
	} catch (err) {
		toast.error(errorMessage(err, i18n.t('orgSwitch.failed')));
		return false;
	}
	await openOrganization(to);
	return true;
}
