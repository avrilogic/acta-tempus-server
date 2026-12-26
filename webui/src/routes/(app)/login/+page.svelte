<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import LoginCard from '#lib/components/auth/LoginCard.svelte';
	import { i18n } from '#lib/i18n/index.js';
	import { isPlatformOnly } from '#lib/permissions.js';
	import { safeRedirect } from '#lib/safe-redirect.js';
	import type { CurrentUser } from '#lib/types.js';

	let { data } = $props();

	async function start(user: CurrentUser) {
		const home = isPlatformOnly(user) ? resolve('/(app)/admin') : resolve('/(app)');
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- a path of this app
		await goto(safeRedirect(page.url.searchParams.get('redirectTo')) ?? home);
	}
</script>

<svelte:head><title>{i18n.t('auth.loginTitle')} – {i18n.t('app.name')}</title></svelte:head>

<LoginCard status={data.status} done={start} />
