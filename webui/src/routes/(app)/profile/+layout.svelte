<script lang="ts">
	import { resolve } from '$app/paths';
	import SectionTabs from '#lib/components/SectionTabs.svelte';
	import { i18n } from '#lib/i18n/index.js';

	let { data, children } = $props();

	const tabs = $derived.by(() => {
		void i18n.locale;
		return [
			{ href: resolve('/(app)/profile'), label: i18n.t('account.tab.profile'), exact: true },
			{ href: resolve('/(app)/profile/notifications'), label: i18n.t('account.tab.notifications') },
			// The session of a provider opens its organisation, not the account.
			...(data.me?.onlyThisOrg
				? []
				: [
						{
							href: resolve('/(app)/profile/organizations'),
							label: i18n.t('account.tab.organizations'),
							testId: 'tab-organizations'
						}
					]),
			{
				href: resolve('/(app)/profile/api-keys'),
				label: i18n.t('account.tab.apiKeys'),
				testId: 'tab-api-keys'
			}
		];
	});
</script>

<div class="page">
	<div class="page__header">
		<div>
			<h1 class="page__title">{i18n.t('account.title')}</h1>
			<p class="page__sub">{i18n.t('account.subtitle')}</p>
		</div>
	</div>
	<SectionTabs {tabs} label={i18n.t('account.title')} />
	{@render children()}
</div>
