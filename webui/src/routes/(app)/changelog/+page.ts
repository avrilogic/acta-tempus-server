import { parseChangelog } from '#lib/changelog.js';
import type { PageLoad } from './$types';

/**
 * "Was ist neu" (docu/release.md): the repository's changelog in the person's
 * language, built into the app; only this page loads it, and only that language.
 */
export const load: PageLoad = async ({ parent }) => {
	const { locale } = await parent();
	const { default: text } = await (locale === 'de'
		? import('../../../../../CHANGELOG.de.md?raw')
		: import('../../../../../CHANGELOG.md?raw'));
	return { versions: parseChangelog(text) };
};
