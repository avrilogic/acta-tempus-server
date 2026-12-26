import { resolve } from '$app/paths';
import { toast } from 'svelte-sonner';
import { errorText } from './api.js';
import { signOut } from './calls/session.js';

/** Ends the session and leads to the sign-in page. */
export const leave = () => signOutTo(resolve('/(app)/login'));

/** Ends the session and opens `path`, a page for visitors. */
export async function signOutTo(path: string): Promise<void> {
	try {
		await signOut();
	} catch (err) {
		toast.error(errorText(err));
		return;
	}
	// A new page and not `goto`: the timer, the notifications and all else that is
	// kept in memory must not greet the next person at this browser.
	location.assign(path);
}
