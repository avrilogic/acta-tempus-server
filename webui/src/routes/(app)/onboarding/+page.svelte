<script lang="ts">
	import SetupWizard from '#lib/components/SetupWizard.svelte';
	import { i18n } from '#lib/i18n/index.js';

	let { data } = $props();
</script>

<svelte:head><title>{i18n.t('onboarding.pageTitle')}</title></svelte:head>

<SetupWizard
	variant={data.currentUser?.accountKind === 'solo' ? 'solo' : 'orgadmin'}
	organization={data.organization}
	activities={data.activities}
	customers={data.customers}
	projects={data.projects}
/>
