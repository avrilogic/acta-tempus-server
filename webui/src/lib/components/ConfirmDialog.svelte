<!--
	Confirmation for destructive actions, built on shadcn's AlertDialog (focus
	stays inside, Escape and "Abbrechen" cancel). For imperative use, see
	`confirmDialog()` in `lib/confirm.svelte.ts`.
-->
<script lang="ts">
	import * as AlertDialog from '#lib/components/ui/alert-dialog/index.js';
	import { i18n } from '#lib/i18n/index.js';

	let {
		open = $bindable(false),
		title,
		description,
		confirmLabel,
		destructive = true,
		onConfirm,
		onCancel,
		onDone
	}: {
		open?: boolean;
		title: string;
		description?: string;
		confirmLabel?: string;
		destructive?: boolean;
		onConfirm?: () => unknown;
		onCancel?: () => void;
		/** After `onConfirm` has finished. */
		onDone?: () => void;
	} = $props();

	let busy = $state(false);

	const confirmStyle = $derived(destructive ? 'background:var(--danger)' : undefined);

	async function confirm() {
		busy = true;
		try {
			await onConfirm?.();
		} finally {
			busy = false;
			open = false;
			onDone?.();
		}
	}

	function handleOpenChange(next: boolean) {
		if (!next && !busy) onCancel?.();
	}
</script>

<AlertDialog.Root bind:open onOpenChange={handleOpenChange}>
	<AlertDialog.Content>
		<AlertDialog.Header>
			<AlertDialog.Title>{title}</AlertDialog.Title>
			{#if description}
				<AlertDialog.Description>{description}</AlertDialog.Description>
			{/if}
		</AlertDialog.Header>
		<AlertDialog.Footer>
			<AlertDialog.Cancel disabled={busy}>{i18n.t('common.cancel')}</AlertDialog.Cancel>
			<AlertDialog.Action disabled={busy} style={confirmStyle} onclick={confirm}>
				{confirmLabel ?? i18n.t('common.delete')}
			</AlertDialog.Action>
		</AlertDialog.Footer>
	</AlertDialog.Content>
</AlertDialog.Root>
