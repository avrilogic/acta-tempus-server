<!-- Drop files here or pick them (docu/feat/collaboration D1). When uploads are
	off, it explains why instead of offering a dead button (P4). -->
<script lang="ts">
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { CloudUploadIcon } from '@hugeicons/core-free-icons';
	import { i18n } from '#lib/i18n/index.js';
	import { formatBytes } from '#lib/files.js';

	let {
		onFiles,
		disabledReason = null,
		maxBytes = null,
		compact = false
	}: {
		onFiles: (files: File[]) => void;
		/** Shown instead of the drop area, e.g. "uploads are switched off". */
		disabledReason?: string | null;
		maxBytes?: number | null;
		compact?: boolean;
	} = $props();

	let input = $state<HTMLInputElement | null>(null);
	let dragging = $state(false);

	function take(list: FileList | null | undefined) {
		const files = [...(list ?? [])];
		if (files.length > 0) onFiles(files);
	}
</script>

{#if disabledReason}
	<div class="dropzone dropzone--off" data-testid="uploads-disabled">{disabledReason}</div>
{:else}
	<button
		type="button"
		class={['dropzone', { 'dropzone--compact': compact, 'dropzone--over': dragging }]}
		data-testid="dropzone"
		onclick={() => input?.click()}
		ondragenter={(e) => {
			e.preventDefault();
			dragging = true;
		}}
		ondragover={(e) => e.preventDefault()}
		ondragleave={() => (dragging = false)}
		ondrop={(e) => {
			e.preventDefault();
			dragging = false;
			take(e.dataTransfer?.files);
		}}
	>
		<HugeiconsIcon icon={CloudUploadIcon} size={compact ? 18 : 24} strokeWidth={1.6} />
		<span class="dropzone__text">
			<strong>{i18n.t('files.dropTitle')}</strong>
			{#if maxBytes}<span>{i18n.t('files.dropHint', { size: formatBytes(maxBytes) })}</span>{/if}
		</span>
	</button>
	<input
		bind:this={input}
		type="file"
		multiple
		hidden
		data-testid="file-input"
		onchange={(e) => {
			take(e.currentTarget.files);
			e.currentTarget.value = '';
		}}
	/>
{/if}

<style>
	.dropzone {
		width: 100%;
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 12px;
		padding: 18px 16px;
		border: 1.5px dashed var(--line);
		border-radius: var(--r-3, 8px);
		background: var(--paper, #fafafa);
		color: var(--slate);
		cursor: pointer;
		font-size: 13px;
		text-align: left;
		transition:
			border-color 120ms,
			background 120ms;
	}
	.dropzone:hover,
	.dropzone--over {
		border-color: var(--wine);
		background: color-mix(in srgb, var(--wine) 6%, transparent);
		color: var(--ink);
	}
	.dropzone--compact {
		padding: 10px 12px;
	}
	.dropzone__text {
		display: flex;
		flex-direction: column;
	}
	.dropzone__text strong {
		color: var(--ink);
		font-weight: 600;
	}
	.dropzone__text span {
		font-size: 12px;
	}
	.dropzone--off {
		cursor: default;
		border-style: solid;
		justify-content: flex-start;
	}
</style>
