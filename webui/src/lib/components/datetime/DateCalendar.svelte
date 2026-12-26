<!-- Month calendar of the own date fields (specs/011 D5): bits-ui's calendar
	from the shadcn parts, weeks from Monday, the app's language, the WAI-ARIA
	keys bits-ui leaves out, German labels on the month buttons. A period is
	drawn over the single calendar (`range`); the period field decides which
	end a click sets. -->
<script lang="ts">
	import { untrack } from 'svelte';
	import { Calendar as CalendarPrimitive } from 'bits-ui';
	import * as Calendar from '#lib/components/ui/calendar/index.js';
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { ArrowLeft01Icon, ArrowRight01Icon } from '@hugeicons/core-free-icons';
	import { getLocalTimeZone, today as todayIn, type DateValue } from '@internationalized/date';
	import { i18n } from '#lib/i18n/index.js';
	import { cn } from '#lib/utils.js';
	import { handleExtraCalendarKeys, toCalendarDate, toDayKey } from './calendar-keys.js';

	let {
		value = '',
		min,
		max,
		label,
		touch = false,
		numberOfMonths = 1,
		range,
		onpick,
		onhover
	}: {
		/** Selected day (`YYYY-MM-DD`), '' for none: gets the focus when the calendar opens. */
		value?: string;
		min?: string | null;
		max?: string | null;
		/** Accessible name of the grid. */
		label: string;
		/** Phone sheet: days of at least 44 px. */
		touch?: boolean;
		numberOfMonths?: number;
		/** A period to draw: its ends and the days between. */
		range?: { from: string; to: string };
		onpick: (key: string) => void;
		/** The day under the pointer, for the period's preview. */
		onhover?: (key: string | null) => void;
	} = $props();

	const tz = getLocalTimeZone();
	const todayDate = todayIn(tz);
	const todayKey = toDayKey(todayDate);

	const selected = $derived(toCalendarDate(value));
	const minValue = $derived(toCalendarDate(min));
	const maxValue = $derived(toCalendarDate(max));

	function clampToRange(date: DateValue): DateValue {
		if (minValue && date.compare(minValue) < 0) return minValue;
		if (maxValue && date.compare(maxValue) > 0) return maxValue;
		return date;
	}

	let placeholder = $state<DateValue>(
		untrack(() => selected ?? toCalendarDate(range?.from) ?? clampToRange(todayDate))
	);
	let root = $state<HTMLElement | null>(null);

	const years = $derived.by(() => {
		const around = [todayDate.year, placeholder.year, selected?.year ?? todayDate.year];
		const from = minValue?.year ?? Math.min(...around) - 10;
		const to = maxValue?.year ?? Math.max(...around) + 10;
		return Array.from({ length: Math.max(1, to - from + 1) }, (_, i) => from + i);
	});

	function dayClass(key: string): string {
		if (!range?.from) return '';
		const end = range.to || range.from;
		const lo = range.from <= end ? range.from : end;
		const hi = range.from <= end ? end : range.from;
		if (key < lo || key > hi) return '';
		if (key === lo && key === hi) return 'dt-day--single';
		if (key === lo) return 'dt-day--start';
		if (key === hi) return 'dt-day--end';
		return 'dt-day--middle';
	}
</script>

<CalendarPrimitive.Root
	type="single"
	bind:ref={root}
	value={selected}
	onValueChange={(v) => {
		if (v) onpick(toDayKey(v));
	}}
	bind:placeholder
	locale={i18n.locale}
	weekStartsOn={1}
	weekdayFormat="short"
	fixedWeeks
	preventDeselect
	disableDaysOutsideMonth={numberOfMonths > 1}
	{numberOfMonths}
	{minValue}
	{maxValue}
	calendarLabel={label}
	onkeydown={(e: KeyboardEvent) =>
		handleExtraCalendarKeys(e, {
			root,
			min: minValue,
			max: maxValue,
			setPlaceholder: (d) => (placeholder = d)
		})}
	onpointerleave={() => onhover?.(null)}
	class={cn(
		'dt-calendar p-3 [--cell-radius:var(--r-3)]',
		numberOfMonths > 1 && 'dt-calendar--multi',
		touch
			? 'dt-calendar--touch [--cell-size:min(3rem,calc((100vw-3rem)/7))]'
			: '[--cell-size:2.25rem]'
	)}
>
	{#snippet children({ months, weekdays })}
		<Calendar.Months>
			<Calendar.Nav>
				<CalendarPrimitive.PrevButton>
					{#snippet child({ props })}
						<button
							{...props}
							type="button"
							class="dt-calendar__nav"
							aria-label={i18n.t('dateInput.prevMonth')}
							title={i18n.t('dateInput.prevMonth')}
						>
							<HugeiconsIcon icon={ArrowLeft01Icon} strokeWidth={2} class="size-4" />
						</button>
					{/snippet}
				</CalendarPrimitive.PrevButton>
				<CalendarPrimitive.NextButton>
					{#snippet child({ props })}
						<button
							{...props}
							type="button"
							class="dt-calendar__nav"
							aria-label={i18n.t('dateInput.nextMonth')}
							title={i18n.t('dateInput.nextMonth')}
						>
							<HugeiconsIcon icon={ArrowRight01Icon} strokeWidth={2} class="size-4" />
						</button>
					{/snippet}
				</CalendarPrimitive.NextButton>
			</Calendar.Nav>
			{#each months as month, monthIndex (month)}
				<Calendar.Month>
					<Calendar.Header>
						<Calendar.Caption
							captionLayout={numberOfMonths > 1 ? 'label' : 'dropdown'}
							months={undefined}
							monthFormat="long"
							{years}
							yearFormat="numeric"
							month={month.value}
							bind:placeholder
							locale={i18n.locale}
							{monthIndex}
						/>
					</Calendar.Header>
					<Calendar.Grid>
						<Calendar.GridHead>
							<Calendar.GridRow class="select-none">
								{#each weekdays as weekday, i (i)}
									<Calendar.HeadCell>{weekday.replace('.', '').slice(0, 2)}</Calendar.HeadCell>
								{/each}
							</Calendar.GridRow>
						</Calendar.GridHead>
						<Calendar.GridBody>
							{#each month.weeks as weekDates (weekDates)}
								<Calendar.GridRow class="mt-1 w-full">
									{#each weekDates as date (date)}
										{const key = $derived(toDayKey(date))}
										{const inMonth = $derived(date.month === month.value.month)}
										<Calendar.Cell {date} month={month.value}>
											<Calendar.Day
												class={cn('dt-day', inMonth && dayClass(key))}
												aria-current={key === todayKey ? 'date' : undefined}
												onpointerenter={() => onhover?.(key)}
											/>
										</Calendar.Cell>
									{/each}
								</Calendar.GridRow>
							{/each}
						</Calendar.GridBody>
					</Calendar.Grid>
				</Calendar.Month>
			{/each}
		</Calendar.Months>
	{/snippet}
</CalendarPrimitive.Root>

<style>
	:global(.dt-calendar__nav) {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		width: var(--cell-size);
		height: var(--cell-size);
		border-radius: var(--r-3);
		color: var(--slate);
	}
	:global(.dt-calendar__nav:hover:not(:disabled)) {
		background: var(--paper);
		color: var(--ink);
	}
	:global(.dt-calendar__nav:disabled) {
		opacity: 0.4;
	}
	:global(.dt-calendar__nav:focus-visible) {
		outline: 2px solid var(--wine);
		outline-offset: -2px;
	}
	:global(.dt-calendar .dt-day) {
		font-size: 14px;
		font-variant-numeric: tabular-nums;
	}
	:global(.dt-calendar--touch .dt-day) {
		font-size: 16px;
	}
	:global(.dt-calendar .dt-day:focus-visible) {
		outline: 2px solid var(--wine);
		outline-offset: -2px;
	}
	:global(.dt-calendar .dt-day[aria-current='date']:not([data-selected])) {
		font-weight: 700;
		color: var(--wine);
	}
	/* Two months side by side: the days of the neighbour month are already shown there. */
	:global(.dt-calendar--multi .dt-day[data-outside-month]) {
		visibility: hidden;
	}
	:global(.dt-calendar .dt-day.dt-day--middle) {
		background: var(--wine-tint);
		color: var(--ink);
		border-radius: 0;
	}
	:global(.dt-calendar .dt-day.dt-day--start),
	:global(.dt-calendar .dt-day.dt-day--end),
	:global(.dt-calendar .dt-day.dt-day--single) {
		background: var(--wine);
		color: var(--white);
	}
	:global(.dt-calendar .dt-day.dt-day--start) {
		border-start-end-radius: 0;
		border-end-end-radius: 0;
	}
	:global(.dt-calendar .dt-day.dt-day--end) {
		border-start-start-radius: 0;
		border-end-start-radius: 0;
	}
</style>
