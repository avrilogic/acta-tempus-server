<!-- Date and time side by side in one group (specs/011 D10): `bind:date`
	(`YYYY-MM-DD`) and `bind:time` (`HH:MM`), as the timer and entry dialogs
	keep them. The label of the group points at the date field (`id`). -->
<script lang="ts">
	import { i18n } from '#lib/i18n/index.js';
	import { cn } from '#lib/utils.js';
	import DateInput from './DateInput.svelte';
	import TimeInput from './TimeInput.svelte';

	let {
		date = $bindable(''),
		time = $bindable(''),
		id,
		timeId,
		dateLabel,
		timeLabel,
		groupLabel,
		labelledby,
		min,
		max,
		disabled = false,
		required = false,
		class: className,
		ondatechange,
		ontimechange
	}: {
		date?: string;
		time?: string;
		id?: string;
		timeId?: string;
		/** Accessible names of the two fields. */
		dateLabel?: string;
		timeLabel?: string;
		/** Accessible name of the group when no visible label names it. */
		groupLabel?: string;
		/** Id of the visible label that names the group. */
		labelledby?: string;
		min?: string | null;
		max?: string | null;
		disabled?: boolean;
		required?: boolean;
		class?: string;
		ondatechange?: (value: string) => void;
		ontimechange?: (value: string) => void;
	} = $props();

	const uid = $props.id();
	const dateId = $derived(id ?? `datetime-${uid}`);
</script>

<div
	role="group"
	aria-label={groupLabel}
	aria-labelledby={labelledby}
	class={cn('dt-datetime', className)}
>
	<DateInput
		bind:value={date}
		id={dateId}
		label={dateLabel ?? i18n.t('dateInput.date')}
		{min}
		{max}
		{disabled}
		{required}
		onchange={ondatechange}
	/>
	<TimeInput
		bind:value={time}
		id={timeId ?? `${dateId}-time`}
		label={timeLabel ?? i18n.t('dateInput.time')}
		{disabled}
		onchange={ontimechange}
	/>
</div>

<style>
	.dt-datetime {
		display: grid;
		grid-template-columns: minmax(0, 1.25fr) minmax(0, 1fr);
		gap: var(--s-3);
	}
</style>
