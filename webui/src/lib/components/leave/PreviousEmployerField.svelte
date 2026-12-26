<script lang="ts">
	import { Input } from '#lib/components/ui/input/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import { proposePreviousEmployer } from '#lib/calls/leave.js';
	import { i18n } from '#lib/i18n/index.js';
	import { formatDays } from '#lib/leave/format.js';

	/**
	 * § 6 BUrlG for a contract row that starts an employment inside a year
	 * (specs/010 D10, FR-020): leave already granted or paid out by previous
	 * employers in that year. Prefilled only from this organisation's own
	 * records; otherwise the number comes from the previous employer's leave
	 * certificate. Empty or 0 = nothing to deduct.
	 */
	let {
		validFrom,
		userId,
		onchange,
		idPrefix = 'contract'
	}: {
		validFrom: string;
		/** Another member (admins); omitted = own. */
		userId?: string;
		/** The days to deduct; null = none. */
		onchange: (days: number | null) => void;
		idPrefix?: string;
	} = $props();

	let text = $state('');
	let proposal = $state<{ year: number; proposed: number; employer: string } | null>(null);
	let seq = 0;
	/** Typed by hand: a proposal arriving later does not overwrite it. */
	let touched = false;

	$effect(() => {
		const from = validFrom;
		if (!/^\d{4}-\d{2}-\d{2}$/.test(from)) return;
		touched = false;
		const mine = ++seq;
		void proposePreviousEmployer(from, userId)
			.then((p) => {
				if (mine !== seq) return;
				proposal = { year: p.year, proposed: p.proposed, employer: p.employers.join(', ') };
				if (touched) return;
				const value = p.recorded ?? (p.proposed > 0 ? p.proposed : null);
				onchange(value);
				text = value === null ? '' : String(value);
			})
			.catch(() => {});
	});

	function onInput(value: string) {
		touched = true;
		text = value;
		const v = Number(value.replace(',', '.'));
		onchange(value.trim() === '' || Number.isNaN(v) ? null : Math.max(0, v));
	}
</script>

<div class="field prev" data-testid="previous-employer">
	<Label for="{idPrefix}-previous">
		{i18n.t('leave.previous.label', { year: proposal?.year ?? validFrom.slice(0, 4) })}
	</Label>
	<Input
		id="{idPrefix}-previous"
		class="w-24 font-mono"
		inputmode="decimal"
		value={text}
		oninput={(e) => onInput((e.currentTarget as HTMLInputElement).value)}
	/>
	<p class="hint">
		{#if proposal && proposal.proposed > 0}
			{i18n.t('leave.previous.proposed', {
				days: formatDays(proposal.proposed, i18n.locale),
				employer: proposal.employer || i18n.t('leave.balance.employmentDefault')
			})}
		{:else}
			{i18n.t('leave.previous.hint')}
		{/if}
	</p>
</div>

<style>
	.prev {
		margin-top: 8px;
	}

	.hint {
		margin: 2px 0 0;
		font-size: 11px;
		color: var(--slate);
	}
</style>
