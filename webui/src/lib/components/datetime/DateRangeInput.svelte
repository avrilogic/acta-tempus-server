<!-- Period of days (specs/011 D9): two typeable date fields and one calendar
	(two months on the desktop, one on a phone). The button of the field that
	opened it decides which end a click sets: from "Von" the first click is
	the start and the calendar stays open for the end; from "Bis" a click sets
	the end. The end is never before the start. With `halfDays` the first and
	the last day can be half (one choice for a single day: `halfStart`).
	`inline` lets the two fields flow into the parent's grid. Props:
	specs/011-date-time-inputs/contracts/components.md -->
<script lang="ts" module>
	export type DateRange = { from: string; to: string; halfStart: boolean; halfEnd: boolean };
</script>

<script lang="ts">
	import type { Snippet } from 'svelte';
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { Calendar03Icon } from '@hugeicons/core-free-icons';
	import { Label } from '#lib/components/ui/label/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import { i18n } from '#lib/i18n/index.js';
	import { cn } from '#lib/utils.js';
	import { daysBetween } from '#lib/leave/dates.js';
	import { formatDateLong, isDayKey } from '#lib/datetime-input/format.js';
	import DateField from './DateField.svelte';
	import DateCalendar from './DateCalendar.svelte';
	import PickerSurface from './PickerSurface.svelte';

	let {
		from = $bindable(''),
		to = $bindable(''),
		halfStart = $bindable(false),
		halfEnd = $bindable(false),
		halfDays = false,
		fromId,
		toId,
		fromLabel,
		toLabel,
		min,
		max,
		disabled = false,
		toDisabled = false,
		showDays = true,
		inline = false,
		class: className,
		summary,
		onchange
	}: {
		from?: string;
		to?: string;
		halfStart?: boolean;
		halfEnd?: boolean;
		halfDays?: boolean;
		fromId?: string;
		toId?: string;
		fromLabel?: string;
		toLabel?: string;
		min?: string | null;
		max?: string | null;
		disabled?: boolean;
		/** End field disabled: the calendar picks a single day. */
		toDisabled?: boolean;
		/** "5 Tage" (calendar days) under the fields. */
		showDays?: boolean;
		/** The two fields become items of the parent's grid. */
		inline?: boolean;
		class?: string;
		/** Replaces the day count (e.g. working days from the leave preview). */
		summary?: Snippet;
		onchange?: (range: DateRange) => void;
	} = $props();

	const uid = $props.id();
	const ids = $derived({ from: fromId ?? `range-${uid}-from`, to: toId ?? `range-${uid}-to` });

	let open = $state(false);
	let active = $state<'from' | 'to'>('from');
	/** The field whose button opened the calendar: it stays the anchor while both ends are chosen. */
	let openedFrom = $state<'from' | 'to'>('from');
	let hover = $state<string | null>(null);
	let fromBox = $state<HTMLElement | null>(null);
	let toBox = $state<HTMLElement | null>(null);
	let fromButton = $state<HTMLButtonElement | null>(null);
	let toButton = $state<HTMLButtonElement | null>(null);

	const single = $derived(!!from && (!to || to === from));
	const endBeforeStart = $derived(!!from && !!to && to < from);
	const dayCount = $derived(
		isDayKey(from) && (!to || (isDayKey(to) && to >= from)) ? daysBetween(from, to || from) : 0
	);

	function changed() {
		if (single && halfEnd) halfEnd = false;
		onchange?.({ from, to, halfStart, halfEnd });
	}

	function openAt(end: 'from' | 'to') {
		if (open && active === end) {
			open = false;
			return;
		}
		active = toDisabled ? 'from' : end;
		openedFrom = active;
		hover = null;
		open = true;
	}

	function pickDay(key: string) {
		if (toDisabled) {
			from = key;
			open = false;
		} else if (active === 'from') {
			from = key;
			if (to && to < key) to = '';
			active = 'to';
		} else if (from && key < from) {
			from = key;
		} else {
			to = key;
			open = false;
		}
		changed();
	}

	/** The calendar draws the period, with the end under the pointer while choosing it. */
	const drawn = $derived.by(() => {
		if (!from) return undefined;
		const previewEnd = active === 'to' && hover && hover >= from ? hover : to;
		return { from, to: toDisabled ? '' : previewEnd };
	});

	function buttonLabel(end: 'from' | 'to') {
		const value = end === 'from' ? from : to;
		return value
			? i18n.t('dateInput.openCalendarWith', { date: formatDateLong(value, i18n.locale) })
			: i18n.t('dateInput.openCalendar');
	}
</script>

{#snippet calendarButton(end: 'from' | 'to')}
	<button
		bind:this={
			() => (end === 'from' ? fromButton : toButton),
			(el) => (end === 'from' ? (fromButton = el) : (toButton = el))
		}
		type="button"
		class="dt-field__button"
		aria-label={buttonLabel(end)}
		title={i18n.t('dateInput.openCalendar')}
		aria-haspopup="dialog"
		aria-expanded={open && active === end}
		disabled={disabled || (end === 'to' && toDisabled)}
		data-testid="range-picker-{end}"
		onclick={() => openAt(end)}
	>
		<HugeiconsIcon icon={Calendar03Icon} strokeWidth={1.8} class="size-[18px]" />
	</button>
{/snippet}

<div class={cn('dt-range', inline && 'dt-range--inline', className)}>
	<div class="field dt-range__field" bind:this={fromBox}>
		<Label for={ids.from}>{fromLabel ?? i18n.t('dateInput.from')}</Label>
		<DateField
			bind:value={from}
			id={ids.from}
			{min}
			{max}
			{disabled}
			onchange={(v) => {
				if (v && to && to < v) to = v;
				changed();
			}}
			onopen={() => openAt('from')}
		>
			{#snippet trigger()}{@render calendarButton('from')}{/snippet}
		</DateField>
	</div>
	<div class="field dt-range__field" bind:this={toBox}>
		<Label for={ids.to}>{toLabel ?? i18n.t('dateInput.to')}</Label>
		<DateField
			bind:value={to}
			id={ids.to}
			min={from || min}
			{max}
			disabled={disabled || toDisabled}
			ruleError={endBeforeStart ? i18n.t('dateInput.endBeforeStart') : null}
			onchange={changed}
			onopen={() => openAt('to')}
		>
			{#snippet trigger()}{@render calendarButton('to')}{/snippet}
		</DateField>
	</div>

	{#if halfDays && from}
		<div class="dt-range__halves">
			{#if single}
				<label class="dt-range__check">
					<Checkbox
						bind:checked={halfStart}
						{disabled}
						onCheckedChange={changed}
						data-testid="range-half-day"
					/>
					{i18n.t('dateInput.halfDay')}
				</label>
			{:else}
				<label class="dt-range__check">
					<Checkbox
						bind:checked={halfStart}
						{disabled}
						onCheckedChange={changed}
						data-testid="range-half-start"
					/>
					{i18n.t('dateInput.halfStart')}
				</label>
				<label class="dt-range__check">
					<Checkbox
						bind:checked={halfEnd}
						{disabled}
						onCheckedChange={changed}
						data-testid="range-half-end"
					/>
					{i18n.t('dateInput.halfEnd')}
				</label>
			{/if}
		</div>
	{/if}

	{#if summary}
		<div class="dt-range__summary">{@render summary()}</div>
	{:else if showDays && dayCount > 0}
		<p class="dt-range__summary dt-range__days" aria-live="polite" data-testid="range-days">
			{dayCount === 1
				? i18n.t('dateInput.days.one')
				: i18n.t('dateInput.days.other', { count: dayCount })}
		</p>
	{/if}

	<PickerSurface
		bind:open
		title={toDisabled
			? i18n.t('dateInput.pickDate')
			: active === 'from'
				? i18n.t('dateInput.pickFrom')
				: i18n.t('dateInput.pickTo')}
		anchor={openedFrom === 'from' ? fromBox : toBox}
		returnFocus={openedFrom === 'from' ? fromButton : toButton}
	>
		{#snippet children({ touch })}
			<div class="dt-range__picker">
				<!-- On the phone the sheet's title says it already. -->
				<p class={cn('dt-range__step', touch && 'sr-only')} aria-live="polite">
					{toDisabled
						? i18n.t('dateInput.pickDate')
						: active === 'from'
							? i18n.t('dateInput.pickFrom')
							: i18n.t('dateInput.pickTo')}
				</p>
				<DateCalendar
					value={openedFrom === 'from' ? from : to || from}
					{min}
					{max}
					label={active === 'from' ? i18n.t('dateInput.pickFrom') : i18n.t('dateInput.pickTo')}
					{touch}
					numberOfMonths={touch || toDisabled ? 1 : 2}
					range={drawn}
					onpick={pickDay}
					onhover={(key) => (hover = key)}
				/>
			</div>
		{/snippet}
	</PickerSurface>
</div>

<style>
	.dt-range {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
		gap: 10px 12px;
	}
	.dt-range--inline {
		display: contents;
	}
	.dt-range__field {
		margin: 0;
	}
	.dt-range__halves,
	.dt-range__summary {
		grid-column: 1 / -1;
	}
	.dt-range__halves {
		display: flex;
		flex-wrap: wrap;
		gap: 16px;
	}
	.dt-range__check {
		display: flex;
		align-items: center;
		gap: 6px;
		font-size: 13px;
		color: var(--ink);
		cursor: pointer;
	}
	.dt-range__days {
		margin: 0;
		font-size: 12px;
		color: var(--slate);
	}
	.dt-range__picker {
		display: flex;
		flex-direction: column;
	}
	.dt-range__step {
		margin: 10px 14px 0;
		font-size: 12px;
		font-weight: 600;
		color: var(--slate);
	}
</style>
