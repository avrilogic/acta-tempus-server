<script lang="ts">
	import type { Snippet } from 'svelte';
	import * as ContextMenu from '#lib/components/ui/context-menu/index.js';
	import EntryMenuItems from './EntryMenuItems.svelte';
	import type { TimeEntry } from '#lib/types.js';

	/**
	 * Right-click (long-press on touch, context-menu key) on whatever `trigger`
	 * renders opens the entry menu (specs/009 FR-003). `trigger` must spread
	 * `props` onto its root element.
	 */
	let {
		entry,
		trigger,
		disabled = false
	}: {
		entry: TimeEntry;
		trigger: Snippet<[{ props: Record<string, unknown> }]>;
		disabled?: boolean;
	} = $props();
</script>

<ContextMenu.Root>
	<ContextMenu.Trigger {disabled}>
		{#snippet child({ props })}
			{@render trigger({ props })}
		{/snippet}
	</ContextMenu.Trigger>
	<ContextMenu.Content class="min-w-56" data-testid="entry-context-menu">
		<EntryMenuItems {entry} variant="context" />
	</ContextMenu.Content>
</ContextMenu.Root>
