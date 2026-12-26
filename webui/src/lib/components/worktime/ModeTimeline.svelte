<script lang="ts">
	import { Button } from '#lib/components/ui/button/index.js';
	import { DateInput } from '#lib/components/datetime/index.js';
	import * as Select from '#lib/components/ui/select/index.js';
	import { i18n } from '#lib/i18n/index.js';
	import type { RecordingMode, RecordingModeRow } from '#lib/types.js';
	import { localDateKey } from '#lib/utils.js';

	/**
	 * A timeline of the recording mode — the organisation's default or a
	 * model's (specs/012 R4): rows "from this day on", a row to add, delete.
	 */
	let {
		rows,
		idPrefix,
		editable = true,
		canDeleteLast = true,
		emptyText,
		onAdd,
		onDelete
	}: {
		rows: RecordingModeRow[];
		idPrefix: string;
		editable?: boolean;
		/** A model needs at least one row; the organisation does not. */
		canDeleteLast?: boolean;
		/** Shown when the timeline has no row yet. */
		emptyText?: string;
		onAdd: (validFrom: string, mode: RecordingMode) => Promise<unknown>;
		onDelete: (id: string) => Promise<unknown>;
	} = $props();

	let validFrom = $state(localDateKey(new Date()));
	let mode = $state<RecordingMode>('entries');
	let busy = $state(false);

	const modeItems = $derived.by(() => {
		void i18n.locale;
		return [
			{ value: 'entries', label: i18n.t('recording.mode.entries') },
			{ value: 'clock', label: i18n.t('recording.mode.clock') }
		];
	});
	const label = (m: string) => modeItems.find((i) => i.value === m)?.label ?? m;

	const sorted = $derived([...rows].sort((a, b) => a.validFrom.localeCompare(b.validFrom)));
	const current = $derived.by(() => {
		const key = localDateKey(new Date());
		let best: RecordingModeRow | null = null;
		for (const r of sorted) if (r.validFrom <= key) best = r;
		return best?.id ?? null;
	});

	function since(key: string) {
		if (key <= '1970-01-02') return i18n.t('recording.always');
		return i18n.t('recording.since', { date: i18n.formatDate(new Date(`${key}T00:00:00`)) });
	}

	async function add() {
		if (!validFrom) return;
		busy = true;
		try {
			await onAdd(validFrom, mode);
		} finally {
			busy = false;
		}
	}

	async function remove(id: string) {
		busy = true;
		try {
			await onDelete(id);
		} finally {
			busy = false;
		}
	}
</script>

<ul class="timeline">
	{#each sorted as row (row.id)}
		<li class={['timeline__row', { 'timeline__row--current': row.id === current }]}>
			<span class="timeline__from">{since(row.validFrom)}</span>
			<span class="timeline__mode">{label(row.mode)}</span>
			{#if editable && (canDeleteLast || sorted.length > 1)}
				<button
					type="button"
					class="timeline__del"
					disabled={busy}
					aria-label={i18n.t('recording.delete')}
					title={i18n.t('recording.delete')}
					onclick={() => remove(row.id)}
				>
					×
				</button>
			{/if}
		</li>
	{:else}
		<li class="timeline__row timeline__row--empty">
			{emptyText ?? i18n.t('recording.default.empty')}
		</li>
	{/each}
</ul>
{#if editable}
	<div class="timeline__add">
		<DateInput id="{idPrefix}-from" class="w-[170px]" bind:value={validFrom} />
		<Select.Root type="single" bind:value={mode} items={modeItems}>
			<Select.Trigger id="{idPrefix}-mode" class="w-[180px]">{label(mode)}</Select.Trigger>
			<Select.Content>
				{#each modeItems as item (item.value)}
					<Select.Item value={item.value} label={item.label} />
				{/each}
			</Select.Content>
		</Select.Root>
		<Button type="button" variant="outline" disabled={busy || !validFrom} onclick={add}>
			{i18n.t('recording.add')}
		</Button>
	</div>
{/if}

<style>
	.timeline {
		list-style: none;
		margin: 0 0 10px;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 4px;
	}

	.timeline__row {
		display: flex;
		align-items: center;
		gap: 12px;
		padding: 6px 10px;
		border-radius: var(--r-2);
		background: var(--paper);
		font-size: 13px;
	}

	.timeline__row--current {
		box-shadow: inset 3px 0 0 var(--wine);
	}

	.timeline__row--empty {
		color: var(--mute);
	}

	.timeline__from {
		min-width: 120px;
		color: var(--slate);
	}

	.timeline__mode {
		font-weight: 600;
		color: var(--ink);
		flex: 1;
	}

	.timeline__del {
		border: none;
		background: none;
		color: var(--mute);
		font-size: 16px;
		cursor: pointer;
	}

	.timeline__del:hover {
		color: var(--danger);
	}

	.timeline__add {
		display: flex;
		flex-wrap: wrap;
		gap: 8px;
		align-items: center;
	}
</style>
