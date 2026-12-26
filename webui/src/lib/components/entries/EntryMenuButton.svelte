<script lang="ts">
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import EntryMenuItems from './EntryMenuItems.svelte';
	import { i18n } from '#lib/i18n/index.js';
	import type { TimeEntry } from '#lib/types.js';

	/** The "…" button with the entry menu — reachable without a right mouse button. */
	let { entry }: { entry: TimeEntry } = $props();
</script>

<DropdownMenu.Root>
	<DropdownMenu.Trigger>
		{#snippet child({ props })}
			<button
				{...props}
				type="button"
				class="btn btn--icon btn--sm btn--ghost"
				title={i18n.t('entryMenu.label')}
				aria-label={i18n.t('entryMenu.label')}
				data-testid="entry-menu-button"
				onclick={(e) => {
					e.stopPropagation();
					(props.onclick as ((e: MouseEvent) => void) | undefined)?.(e);
				}}
			>
				<svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
					<circle cx="5" cy="12" r="1.8" /><circle cx="12" cy="12" r="1.8" /><circle
						cx="19"
						cy="12"
						r="1.8"
					/>
				</svg>
			</button>
		{/snippet}
	</DropdownMenu.Trigger>
	<DropdownMenu.Content align="end" class="min-w-56" data-testid="entry-dropdown-menu">
		<EntryMenuItems {entry} variant="dropdown" />
	</DropdownMenu.Content>
</DropdownMenu.Root>
