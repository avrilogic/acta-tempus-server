import { browser } from '$app/env';
import { redirect } from '@sveltejs/kit';
import { frameMe, frameOrg } from '#lib/frame.js';
import { resolveLocale } from '#lib/i18n/index.js';
import { lastDoor, rememberDoor } from '#lib/last-door.js';
import { isPlatformOnly } from '#lib/permissions.js';
import { safeRedirect } from '#lib/safe-redirect.js';
import type { LayoutLoad } from './$types';

// A pure SPA: no server rendering, no prerendering.
export const ssr = false;
export const prerender = false;

/** Pages for visitors. */
const isPublic = (path: string) =>
	path === '/login' ||
	path === '/register' ||
	path === '/forgot-password' ||
	path === '/connect' ||
	path.startsWith('/join/') ||
	path.startsWith('/enter/');
/** What opens although the active organisation waits for its provider (specs/020). */
const BESIDE_CLOSED = ['/join/', '/enter/', '/connect', '/profile', '/notifications'];
/** Without an organisation only joining and the account pages make sense (docu/feat/collaboration O8). */
const WITHOUT_ORG = [
	'/no-organization',
	'/join/',
	'/enter/',
	'/connect',
	'/profile',
	'/notifications'
];

/**
 * The language chosen last in this browser: the pages before the sign-in speak
 * it too. The cookie `locale` says the same to the server and is not readable here.
 */
const LOCALE_KEY = 'acta:locale';
function lastLocale(chosen: string | null | undefined): string | null {
	try {
		if (chosen) localStorage.setItem(LOCALE_KEY, chosen);
		return localStorage.getItem(LOCALE_KEY);
	} catch {
		return null; // no storage: the browser's language
	}
}

export const load: LayoutLoad = async ({ url, depends }) => {
	depends('acta:frame');
	const path = url.pathname;
	const me = await frameMe();
	const locale = resolveLocale({
		userLocale: me?.currentUser.locale,
		cookieLocale: lastLocale(me?.currentUser.locale),
		acceptLanguage: browser ? navigator.languages.join(',') : null,
		orgDefaultLocale: me?.organization?.defaultLocale
	});
	const user = me?.currentUser;
	if (me) rememberDoor(me.onlyThisOrg ? (me.organization?.slug ?? null) : null);
	if (!user) {
		const to = path === '/login' ? url.searchParams.get('redirectTo') : path + url.search;
		const door = lastDoor();
		// Whoever came through the provider of an organisation goes back to its door.
		if (door && to && (path === '/login' || !isPublic(path)))
			redirect(302, `/enter/${door}?to=${encodeURIComponent(to)}`);
		const back = path === '/' ? '' : `?redirectTo=${encodeURIComponent(path + url.search)}`;
		if (!isPublic(path)) redirect(302, `/login${back}`);
	} else if (
		me.closedOrg &&
		!BESIDE_CLOSED.some((p) => path.startsWith(p)) &&
		!(user.isSuperadmin && path.startsWith('/admin'))
	) {
		const to = path === '/login' ? url.searchParams.get('redirectTo') : path + url.search;
		redirect(302, `/enter/${me.closedOrg.slug}?to=${encodeURIComponent(to ?? '/')}`);
	} else if (me.needsOnboarding) {
		// The door first: whose setup it is depends on the organisation.
		if (path !== '/onboarding' && !path.startsWith('/enter/')) redirect(302, '/onboarding');
	} else if (path === '/login') {
		const start = isPlatformOnly(user) ? '/admin' : '/';
		redirect(302, safeRedirect(url.searchParams.get('redirectTo')) ?? start);
	} else if (path === '/onboarding') {
		redirect(302, '/');
	} else if (!user.orgId && !user.isSuperadmin && !WITHOUT_ORG.some((p) => path.startsWith(p))) {
		redirect(302, '/no-organization');
	}

	return {
		currentUser: user ?? null,
		organization: me?.organization ?? null,
		uploads: me?.uploads ?? null,
		memberships: me?.memberships ?? [],
		me,
		openAgentReports: me?.openAgentReports ?? 0,
		personReportsEnabled: me?.personReportsEnabled ?? false,
		locale,
		...(await frameOrg(user?.orgId ?? null))
	};
};
