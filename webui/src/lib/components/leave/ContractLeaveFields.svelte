<script lang="ts">
	import { untrack } from 'svelte';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import { i18n } from '#lib/i18n/index.js';
	import { statutoryMinimum } from '#lib/leave/entitlement.js';
	import { formatDays, isoWeekdayLabels } from '#lib/leave/format.js';

	/**
	 * Leave days per year, working days and (personal organisations) employer of
	 * a contract row, with the warning below the statutory minimum (specs/010
	 * FR-003, FR-006). Used in the profile and in the member settings.
	 */
	let {
		leaveDays = $bindable(),
		workDays = $bindable(),
		employer = $bindable(''),
		personal = false,
		idPrefix = 'contract'
	}: {
		leaveDays: number | null;
		workDays: number[];
		employer?: string;
		personal?: boolean;
		idPrefix?: string;
	} = $props();

	const labels = $derived(isoWeekdayLabels(i18n.locale));
	const minimum = $derived(statutoryMinimum(workDays.length));
	const below = $derived(leaveDays !== null && leaveDays < minimum);

	function toggle(iso: number) {
		if (workDays.includes(iso)) {
			if (workDays.length > 1) workDays = workDays.filter((d) => d !== iso);
		} else {
			workDays = [...workDays, iso].sort((a, b) => a - b);
		}
	}

	// An empty field means "no leave account" (FR-003): null, not 0.
	const parse = (value: string) => {
		const n = Number(value.replace(',', '.'));
		return value.trim() === '' || Number.isNaN(n) ? null : n;
	};
	let leaveText = $state('');
	// Follow a value set from outside (a new default), not the field's own typing ("2." stays).
	$effect(() => {
		const outside = leaveDays;
		if (untrack(() => parse(leaveText)) !== outside) {
			leaveText = outside === null ? '' : String(outside);
		}
	});
	function onLeaveInput(value: string) {
		leaveText = value;
		leaveDays = parse(value);
	}
</script>

<div class="leave-fields">
	<div class="field">
		<Label for="{idPrefix}-leave">{i18n.t('contracts.leaveDays')}</Label>
		<Input
			id="{idPrefix}-leave"
			type="number"
			min="0"
			max="366"
			step="0.5"
			class="w-24 font-mono"
			value={leaveText}
			oninput={(e) => onLeaveInput((e.currentTarget as HTMLInputElement).value)}
		/>
		<p class="hint">{i18n.t('contracts.leaveDaysHint')}</p>
	</div>
	<div class="field">
		<Label>{i18n.t('contracts.workDays')}</Label>
		<div class="days" role="group" aria-label={i18n.t('contracts.workDays')}>
			{#each [1, 2, 3, 4, 5, 6, 7] as iso (iso)}
				<button
					type="button"
					class={['day', { 'day--on': workDays.includes(iso) }]}
					aria-pressed={workDays.includes(iso)}
					onclick={() => toggle(iso)}
				>
					{labels[iso]}
				</button>
			{/each}
		</div>
		<p class="hint">{i18n.t('contracts.daysPerWeek', { n: workDays.length })}</p>
	</div>
	{#if personal}
		<div class="field">
			<Label for="{idPrefix}-employer">{i18n.t('contracts.employer')}</Label>
			<Input
				id="{idPrefix}-employer"
				type="text"
				bind:value={employer}
				placeholder={i18n.t('contracts.employerPlaceholder')}
			/>
		</div>
	{/if}
</div>
{#if below}
	<p class="warn" role="status">
		{i18n.t('contracts.belowMinimum', {
			min: formatDays(minimum, i18n.locale),
			days: workDays.length
		})}
	</p>
{/if}

<style>
	.leave-fields {
		display: grid;
		grid-template-columns: auto 1fr auto;
		gap: 10px 16px;
		align-items: start;
		margin-top: 10px;
	}

	.field {
		margin: 0;
	}

	.days {
		display: flex;
		gap: 4px;
		flex-wrap: wrap;
	}

	.day {
		width: 32px;
		height: 32px;
		border-radius: var(--r-2, 6px);
		border: 1px solid var(--line);
		background: transparent;
		color: var(--slate);
		font-size: 11px;
		font-weight: 700;
		cursor: pointer;
	}

	.day--on {
		border-color: var(--wine);
		background: var(--wine);
		color: #fff;
	}

	.hint {
		font-size: 11px;
		color: var(--mute);
		margin: 4px 0 0;
		max-width: 220px;
	}

	.warn {
		margin: 8px 0 0;
		font-size: 12px;
		color: var(--warning, #b7791f);
	}

	@media (max-width: 640px) {
		.leave-fields {
			grid-template-columns: 1fr;
		}
	}
</style>
