<script lang="ts">
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { File02Icon, Image01Icon, Note01Icon, Pdf01Icon } from '@hugeicons/core-free-icons';
	import { fileKind } from '#lib/files.js';

	let { mimeType, size = 16 }: { mimeType: string; size?: number } = $props();

	const ICONS = {
		image: Image01Icon,
		pdf: Pdf01Icon,
		markdown: Note01Icon,
		text: Note01Icon,
		other: File02Icon
	};
	const kind = $derived(fileKind(mimeType));
</script>

<span class="file-icon file-icon--{kind}">
	<HugeiconsIcon icon={ICONS[kind]} {size} strokeWidth={1.7} />
</span>

<style>
	.file-icon {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		flex-shrink: 0;
		width: 30px;
		height: 30px;
		border-radius: 7px;
		background: var(--bg-sub);
		color: var(--slate);
	}
	.file-icon--image {
		background: color-mix(in srgb, #2e7d5b 14%, transparent);
		color: #2e7d5b;
	}
	.file-icon--pdf {
		background: color-mix(in srgb, #a8312e 14%, transparent);
		color: #a8312e;
	}
	.file-icon--markdown,
	.file-icon--text {
		background: color-mix(in srgb, var(--wine) 12%, transparent);
		color: var(--wine);
	}
</style>
