<!-- The address of an organisation, to copy. -->
<script lang="ts">
	import { page } from '$app/state';
	import { Copy01Icon } from '@hugeicons/core-free-icons';
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { copyText } from '#lib/components/agent/copy.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { i18n } from '#lib/i18n/index.js';
	import { orgAddress } from '#lib/org-address.js';

	let { slug }: { slug: string } = $props();

	const address = $derived(orgAddress(slug, page.data.me?.orgHosts ?? false, page.url));
	let shown = $state<HTMLElement>();
</script>

<span class="address">
	<code bind:this={shown} data-testid="org-address">{address}</code>
	<Button
		size="icon-sm"
		variant="ghost"
		aria-label={i18n.t('settings.addressCopy')}
		title={i18n.t('settings.addressCopy')}
		onclick={() => copyText(address, shown)}
	>
		<HugeiconsIcon icon={Copy01Icon} />
	</Button>
</span>

<style>
	.address {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		max-width: 100%;
	}
	code {
		min-width: 0;
		font-size: 13px;
		overflow-wrap: anywhere;
	}
</style>
