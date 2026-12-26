<script lang="ts">
	import { resolve } from '$app/paths';
	import { goto } from '$app/navigation';
	import { stopwatch } from '#lib/stopwatch.svelte.js';
	import { i18n } from '#lib/i18n/index.js';
	import * as ContextMenu from '#lib/components/ui/context-menu/index.js';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';

	type Props = {
		proj: { id: string };
		variant: 'dropdown' | 'context';
		onEdit: () => void;
		onDelete: () => void;
	};

	let { proj, variant, onEdit, onDelete }: Props = $props();

	const Item = $derived(variant === 'dropdown' ? DropdownMenu.Item : ContextMenu.Item);
	const Separator = $derived(
		variant === 'dropdown' ? DropdownMenu.Separator : ContextMenu.Separator
	);
</script>

<Item disabled={stopwatch.state !== 'idle'} onSelect={() => stopwatch.start(proj.id)}>
	<svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
		<polygon points="5 3 19 12 5 21 5 3" />
	</svg>
	{i18n.t('projects.action.startTimer')}
</Item>
<Item onSelect={() => goto(resolve('/(app)/projects/[id]', { id: String(proj.id) }))}>
	<svg
		width="14"
		height="14"
		viewBox="0 0 24 24"
		fill="none"
		stroke="currentColor"
		stroke-width="2"
		aria-hidden="true"
	>
		<path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z" /><circle cx="12" cy="12" r="3" />
	</svg>
	{i18n.t('projects.action.openDetails')}
</Item>
<Item onSelect={onEdit}>
	<svg
		width="14"
		height="14"
		viewBox="0 0 24 24"
		fill="none"
		stroke="currentColor"
		stroke-width="2"
		aria-hidden="true"
	>
		<path d="M11 4H4a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7" /><path
			d="M18.5 2.5a2.121 2.121 0 0 1 3 3L12 15l-4 1 1-4 9.5-9.5z"
		/>
	</svg>
	{i18n.t('common.edit')}
</Item>
<Separator />
<Item variant="destructive" onSelect={onDelete}>
	<svg
		width="14"
		height="14"
		viewBox="0 0 24 24"
		fill="none"
		stroke="currentColor"
		stroke-width="2"
		aria-hidden="true"
	>
		<polyline points="3 6 5 6 21 6" /><path d="M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6" />
	</svg>
	{i18n.t('common.delete')}
</Item>
