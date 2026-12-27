<!-- The address of an organisation, to copy. -->
<script lang="ts">
	import { page } from '$app/state';
	import { orgAddress } from '#lib/org-address.js';
	import CopyLine from './CopyLine.svelte';

	let { slug }: { slug: string } = $props();
</script>

<CopyLine text={orgAddress(slug, page.data.me?.orgHosts ?? false, page.url)} testId="org-address" />
