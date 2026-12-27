<script lang="ts">
	import { resolve } from '$app/paths';
	import SectionTabs from '#lib/components/SectionTabs.svelte';
	import { isSolo } from '#lib/permissions.js';
	import { i18n } from '#lib/i18n/index.js';

	let { data, children } = $props();

	const solo = $derived(data.currentUser ? isSolo(data.currentUser) : false);

	// Organisation area (docu/feat/collaboration S1); a solo workspace only has
	// its activities here — working days and contracts are on the profile.
	const tabs = $derived.by(() => {
		void i18n.locale;
		if (solo) return [];
		return [
			{ href: resolve('/(app)/settings'), label: i18n.t('settings.tab.general'), exact: true },
			{
				href: resolve('/(app)/settings/users'),
				label: i18n.t('settings.tab.members'),
				testId: 'tab-members'
			},
			{
				href: resolve('/(app)/settings/sign-in'),
				label: i18n.t('settings.tab.signIn'),
				testId: 'tab-sign-in'
			},
			{ href: resolve('/(app)/settings/activities'), label: i18n.t('settings.tab.activities') },
			{ href: resolve('/(app)/settings/worktime'), label: i18n.t('settings.tab.worktime') }
		];
	});
</script>

<div class="page">
	<div class="page__header">
		<div>
			<h1 class="page__title">
				{solo ? i18n.t('nav.workspaceSettings') : i18n.t('settings.title')}
			</h1>
			<p class="page__sub">{data.organization?.name ?? ''}</p>
		</div>
	</div>
	{#if tabs.length > 0}
		<SectionTabs {tabs} label={i18n.t('settings.title')} />
	{/if}
	{@render children()}
</div>
