<script lang="ts">
	import { getContext } from 'svelte';
	import * as ContextMenu from '#lib/components/ui/context-menu/index.js';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import { appstate } from '#lib/appstate.svelte.js';
	import { stopwatch } from '#lib/stopwatch.svelte.js';
	import { can } from '#lib/store/user.js';
	import { i18n } from '#lib/i18n/index.js';
	import { sameDay } from '#lib/utils.js';
	import { shiftDays, onDay } from '#lib/datetime.js';
	import {
		continueEntry,
		deleteEntry,
		duplicateEntry,
		moveEntry,
		setBillable
	} from '#lib/entry-actions.js';
	import type { TimeEntry } from '#lib/types.js';

	/**
	 * The actions on one entry (specs/009 FR-003), for the right-click menu and
	 * the "…" button alike — the same items in both, as in ProjektAktionenItems.
	 */
	let { entry, variant }: { entry: TimeEntry; variant: 'context' | 'dropdown' } = $props();

	const openEditModal =
		getContext<(entry: TimeEntry, opts?: { history?: boolean }) => void>('openEditModal');
	const openDocs = getContext<(entry: TimeEntry) => void>('openDocs');

	const M = $derived(variant === 'dropdown' ? DropdownMenu : ContextMenu);

	const prevDay = $derived(shiftDays(entry.startedAt, -1));
	const nextDay = $derived(shiftDays(entry.startedAt, 1));
	const isToday = $derived(sameDay(new Date(entry.startedAt), new Date()));
	const mayDelete = $derived($can('entries:delete:own') || $can('entries:delete:any'));
</script>

<M.Item onSelect={() => openEditModal(entry)} data-testid="entry-menu-edit">
	<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
		<path d="M11 4H4a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7" /><path
			d="M18.5 2.5a2.121 2.121 0 0 1 3 3L12 15l-4 1 1-4 9.5-9.5z"
		/>
	</svg>
	{i18n.t('common.edit')}
</M.Item>
{#if (entry.version ?? 0) > 0}
	<!-- Entries from before the change log (version 0) have no history. -->
	<M.Item onSelect={() => openEditModal(entry, { history: true })} data-testid="entry-menu-history">
		<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
			<path d="M3 12a9 9 0 1 0 3-6.7L3 8" /><polyline points="3 3 3 8 8 8" /><polyline
				points="12 7 12 12 15 14"
			/>
		</svg>
		{i18n.t('entryMenu.history')}
	</M.Item>
{/if}
<M.Item
	disabled={stopwatch.state !== 'idle'}
	onSelect={() => continueEntry(entry)}
	data-testid="entry-menu-continue"
>
	<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
		<polygon points="5 3 19 12 5 21 5 3" />
	</svg>
	{i18n.t('entryMenu.continue')}
</M.Item>
<M.Item onSelect={() => duplicateEntry(entry)} data-testid="entry-menu-duplicate">
	<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
		<rect x="9" y="9" width="13" height="13" rx="2" /><path
			d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"
		/>
	</svg>
	{i18n.t('entryMenu.duplicate')}
</M.Item>
<M.Sub>
	<M.SubTrigger data-testid="entry-menu-move">
		<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
			<polyline points="5 9 2 12 5 15" /><polyline points="19 9 22 12 19 15" /><line
				x1="2"
				y1="12"
				x2="22"
				y2="12"
			/>
		</svg>
		{i18n.t('entryMenu.move')}
	</M.SubTrigger>
	<M.SubContent>
		<M.Item onSelect={() => moveEntry(entry, prevDay)} data-testid="entry-menu-prev-day">
			{i18n.t('entryMenu.prevDay', { date: i18n.formatDate(new Date(prevDay)) })}
		</M.Item>
		<M.Item onSelect={() => moveEntry(entry, nextDay)} data-testid="entry-menu-next-day">
			{i18n.t('entryMenu.nextDay', { date: i18n.formatDate(new Date(nextDay)) })}
		</M.Item>
		{#if !isToday}
			<M.Item
				onSelect={() => moveEntry(entry, onDay(entry.startedAt, new Date()))}
				data-testid="entry-menu-today"
			>
				{i18n.t('entryMenu.today')}
			</M.Item>
		{/if}
		<M.Separator />
		<M.Item onSelect={() => (appstate.moveEntry = entry)} data-testid="entry-menu-pick-date">
			{i18n.t('entryMenu.pickDate')}
		</M.Item>
	</M.SubContent>
</M.Sub>
<M.Item onSelect={() => openDocs(entry)} data-testid="entry-menu-attachments">
	<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
		<path
			d="M21.44 11.05l-9.19 9.19a6 6 0 0 1-8.49-8.49l9.19-9.19a4 4 0 0 1 5.66 5.66l-9.2 9.19a2 2 0 0 1-2.83-2.83l8.49-8.48"
		/>
	</svg>
	{i18n.t('entryMenu.attachments')}
</M.Item>
<M.Item onSelect={() => setBillable(entry, !entry.billable)} data-testid="entry-menu-billable">
	<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
		<line x1="12" y1="1" x2="12" y2="23" /><path
			d="M17 5H9.5a3.5 3.5 0 0 0 0 7h5a3.5 3.5 0 0 1 0 7H6"
		/>
	</svg>
	{entry.billable ? i18n.t('entryMenu.markInternal') : i18n.t('entryMenu.markBillable')}
</M.Item>
{#if mayDelete}
	<M.Separator />
	<M.Item variant="destructive" onSelect={() => deleteEntry(entry)} data-testid="entry-menu-delete">
		<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
			<polyline points="3 6 5 6 21 6" /><path d="M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6" />
		</svg>
		{i18n.t('common.delete')}
	</M.Item>
{/if}
