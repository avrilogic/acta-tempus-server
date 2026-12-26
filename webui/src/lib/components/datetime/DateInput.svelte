<!-- Date field of the app (specs/011): type it, or pick it in a calendar that
	opens as a popover on the desktop and as a sheet on a phone.
	`bind:value` is `YYYY-MM-DD` ('' for none), like the browser field it
	replaces. Props: specs/011-date-time-inputs/contracts/components.md -->
<script lang="ts">
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { Calendar03Icon } from '@hugeicons/core-free-icons';
	import { Button } from '#lib/components/ui/button/index.js';
	import { i18n } from '#lib/i18n/index.js';
	import { cn } from '#lib/utils.js';
	import { addDays } from '#lib/leave/dates.js';
	import { formatDateLong } from '#lib/datetime-input/format.js';
	import { todayKey } from '#lib/datetime-input/parse.js';
	import DateField from './DateField.svelte';
	import DateCalendar from './DateCalendar.svelte';
	import PickerSurface from './PickerSurface.svelte';

	let {
		value = $bindable(''),
		id,
		min,
		max,
		disabled = false,
		required = false,
		invalid = false,
		name,
		label,
		placeholder,
		class: className,
		onchange,
		onkeydown
	}: {
		value?: string;
		id?: string;
		min?: string | null;
		max?: string | null;
		disabled?: boolean;
		required?: boolean;
		invalid?: boolean;
		name?: string;
		label?: string;
		placeholder?: string;
		class?: string;
		onchange?: (value: string) => void;
		onkeydown?: (e: KeyboardEvent) => void;
	} = $props();

	const uid = $props.id();
	const fieldId = $derived(id ?? `date-${uid}`);

	let open = $state(false);
	let wrapper = $state<HTMLElement | null>(null);
	let button = $state<HTMLButtonElement | null>(null);

	const inRange = (key: string) => (!min || key >= min) && (!max || key <= max);

	function pick(key: string) {
		open = false;
		if (key === value) return;
		value = key;
		onchange?.(key);
	}
</script>

<div bind:this={wrapper} class={cn('dt-date', className)}>
	<DateField
		bind:value
		id={fieldId}
		{min}
		{max}
		{disabled}
		{invalid}
		{label}
		{placeholder}
		{onchange}
		{onkeydown}
		onopen={() => (open = true)}
	>
		{#snippet trigger()}
			<button
				bind:this={button}
				type="button"
				class="dt-field__button"
				aria-label={value
					? i18n.t('dateInput.openCalendarWith', { date: formatDateLong(value, i18n.locale) })
					: i18n.t('dateInput.openCalendar')}
				title={i18n.t('dateInput.openCalendar')}
				aria-haspopup="dialog"
				aria-expanded={open}
				{disabled}
				data-testid="date-picker-button"
				onclick={() => (open = !open)}
			>
				<HugeiconsIcon icon={Calendar03Icon} strokeWidth={1.8} class="size-[18px]" />
			</button>
		{/snippet}
	</DateField>
	<PickerSurface
		bind:open
		title={label ?? i18n.t('dateInput.pickDate')}
		anchor={wrapper}
		returnFocus={button}
	>
		{#snippet children({ touch })}
			<DateCalendar
				{value}
				{min}
				{max}
				label={label ?? i18n.t('dateInput.pickDate')}
				{touch}
				onpick={pick}
			/>
		{/snippet}
		{#snippet footer({ touch })}
			{const today = $derived(todayKey())}
			{const yesterday = $derived(addDays(today, -1))}
			{#if !required && value}
				<Button
					type="button"
					variant="ghost"
					size={touch ? 'lg' : 'sm'}
					class="mr-auto"
					onclick={() => pick('')}
				>
					{i18n.t('dateInput.clear')}
				</Button>
			{/if}
			{#if inRange(yesterday)}
				<Button
					type="button"
					variant="outline"
					size={touch ? 'lg' : 'sm'}
					onclick={() => pick(yesterday)}
				>
					{i18n.t('dateInput.yesterday')}
				</Button>
			{/if}
			{#if inRange(today)}
				<Button
					type="button"
					variant="outline"
					size={touch ? 'lg' : 'sm'}
					onclick={() => pick(today)}
				>
					{i18n.t('dateInput.today')}
				</Button>
			{/if}
		{/snippet}
	</PickerSurface>
	{#if name}<input type="hidden" {name} {value} />{/if}
</div>
