<script lang="ts">
	import { Button } from '#lib/components/ui/button/index.js';
	import { previewLeave } from '#lib/calls/leave.js';
	import { i18n } from '#lib/i18n/index.js';
	import { formatDayMonth } from '#lib/leave/format.js';
	import { leaveDaysLabel, recordLeave } from '#lib/leave-actions.js';
	import type { DaySelection } from '#lib/calendar-selection.svelte.js';

	/**
	 * Under a range of selected days (specs/010 UX): "21.12.–01.01. · 7
	 * Urlaubstage · Urlaub eintragen". The count comes from the server's day
	 * costs, so holidays and half days are counted as the dialog counts them.
	 */
	let { selection }: { selection: DaySelection } = $props();

	let total = $state<number | null>(null);
	let seq = 0;

	$effect(() => {
		const from = selection.from;
		const to = selection.to;
		total = null;
		if (!from || !to || selection.dragging) return;
		const mine = ++seq;
		const timer = setTimeout(async () => {
			try {
				const preview = await previewLeave({ from, to, halfStart: false, halfEnd: false });
				if (mine === seq) total = preview.total;
			} catch {
				if (mine === seq) total = null;
			}
		}, 150);
		return () => clearTimeout(timer);
	});

	const dm = (key: string) => formatDayMonth(key, i18n.locale);
</script>

<!-- Hidden while dragging: it would cover the days the pointer moves to. -->
{#if selection.active && !selection.dragging}
	<div class="sel-bar" data-testid="leave-selection-bar" role="status">
		<span class="sel-bar__range">
			{selection.from === selection.to
				? dm(selection.from!)
				: `${dm(selection.from!)} – ${dm(selection.to!)}`}
		</span>
		{#if total !== null}
			<span class="sel-bar__days" data-testid="leave-selection-days">{leaveDaysLabel(total)}</span>
		{/if}
		<Button
			size="sm"
			data-testid="leave-selection-record"
			disabled={total === 0}
			onclick={() => {
				const from = selection.from!;
				const to = selection.to!;
				selection.clear();
				recordLeave(from, to);
			}}
		>
			{i18n.t('leave.selection.record')}
		</Button>
		<button
			type="button"
			class="sel-bar__clear"
			aria-label={i18n.t('leave.selection.clear')}
			title={i18n.t('leave.selection.clear')}
			onclick={() => selection.clear()}
		>
			×
		</button>
	</div>
{/if}

<style>
	.sel-bar {
		position: sticky;
		bottom: 12px;
		z-index: 5;
		display: flex;
		align-items: center;
		gap: 12px;
		margin: 12px auto 0;
		width: fit-content;
		max-width: 100%;
		padding: 8px 10px 8px 16px;
		border-radius: 999px;
		background: var(--ink);
		color: var(--white);
		font-size: 13px;
		box-shadow: 0 6px 20px rgb(0 0 0 / 0.18);
	}

	.sel-bar__range {
		font-weight: 700;
		font-variant-numeric: tabular-nums;
	}

	.sel-bar__days {
		opacity: 0.85;
	}

	.sel-bar__clear {
		border: none;
		background: none;
		color: inherit;
		font-size: 18px;
		line-height: 1;
		cursor: pointer;
		opacity: 0.7;
		padding: 0 4px;
	}

	.sel-bar__clear:hover {
		opacity: 1;
	}
</style>
