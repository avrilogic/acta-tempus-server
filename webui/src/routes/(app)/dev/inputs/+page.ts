import { dev } from '$app/env';
import { error } from '@sveltejs/kit';

/**
 * The own date and time fields on one page (specs/011): for trying them out
 * and for the browser tests of what no page uses yet (half days, min/max).
 * On the dev server, and in a build for a browser that a test drives.
 */
export function load() {
	if (!dev && !navigator.webdriver) error(404, 'Not found');
}
