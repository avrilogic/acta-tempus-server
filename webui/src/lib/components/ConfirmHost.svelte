<!-- Renders the open confirmDialog() request; mounted once in the root layout. -->
<script lang="ts">
	import ConfirmDialog from './ConfirmDialog.svelte';
	import { confirmState, settleConfirm } from '#lib/confirm.svelte.js';

	const current = $derived(confirmState.current);
</script>

{#if current}
	<ConfirmDialog
		open={true}
		title={current.title}
		description={current.description}
		confirmLabel={current.confirmLabel}
		destructive={current.destructive ?? true}
		onConfirm={() => settleConfirm(true)}
		onCancel={() => settleConfirm(false)}
	/>
{/if}
