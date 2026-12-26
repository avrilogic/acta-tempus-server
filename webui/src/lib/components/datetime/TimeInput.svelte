<!-- Time field of the app (specs/011): type `830`, `8:30`, `8` or `jetzt`, or
	choose hour and minute. Always 24-hour. `bind:value` is `HH:MM` ('' for
	none), like the browser field it replaces. Props:
	specs/011-date-time-inputs/contracts/components.md -->
<script lang="ts">
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { Clock01Icon } from '@hugeicons/core-free-icons';
	import { i18n } from '#lib/i18n/index.js';
	import { cn } from '#lib/utils.js';
	import { formatTimeField } from '#lib/datetime-input/format.js';
	import { isCompleteTime, parseTime } from '#lib/datetime-input/parse.js';
	import { stepTime, timeInRange } from '#lib/datetime-input/step.js';
	import ParsedField from './ParsedField.svelte';
	import PickerSurface from './PickerSurface.svelte';
	import TimePickerPanel from './TimePickerPanel.svelte';

	let {
		value = $bindable(''),
		id,
		min,
		max,
		step = 15,
		minuteStep = 5,
		disabled = false,
		invalid = false,
		name,
		label,
		placeholder,
		class: className,
		inputClass,
		onchange,
		onkeydown
	}: {
		value?: string;
		id?: string;
		min?: string | null;
		max?: string | null;
		/** Minutes for Arrow up/down (Shift: 1, Page up/down: 60). */
		step?: number;
		/** Minutes between the buttons of the minute choice. */
		minuteStep?: number;
		disabled?: boolean;
		invalid?: boolean;
		name?: string;
		label?: string;
		placeholder?: string;
		class?: string;
		inputClass?: string;
		onchange?: (value: string) => void;
		onkeydown?: (e: KeyboardEvent) => void;
	} = $props();

	const uid = $props.id();
	const fieldId = $derived(id ?? `time-${uid}`);

	let open = $state(false);
	let wrapper = $state<HTMLElement | null>(null);
	let button = $state<HTMLButtonElement | null>(null);

	function onStep(base: string, e: KeyboardEvent): string | null {
		const now = new Date();
		if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
			const dir = e.key === 'ArrowUp' ? 1 : -1;
			return e.shiftKey
				? stepTime(base, dir, { step: 1, snap: false, now })
				: stepTime(base, dir, { step, snap: true, now });
		}
		if (e.key === 'PageUp' || e.key === 'PageDown')
			return stepTime(base, e.key === 'PageUp' ? 1 : -1, { step: 60, snap: false, now });
		return null;
	}

	const rangeError = $derived.by(() => {
		if (!value || timeInRange(value, min, max)) return null;
		return min && value < min
			? i18n.t('dateInput.tooEarly', { date: min })
			: i18n.t('dateInput.tooLate', { date: max ?? '' });
	});

	function pick(next: string) {
		open = false;
		if (next === value) return;
		value = next;
		onchange?.(next);
	}
</script>

<div bind:this={wrapper} class={cn('dt-time-input', className)}>
	<ParsedField
		bind:value
		id={fieldId}
		{disabled}
		{invalid}
		{label}
		placeholder={placeholder ?? i18n.t('dateInput.timeFormat')}
		hint={i18n.t('dateInput.timeHint')}
		unreadableText={i18n.t('dateInput.invalidTime')}
		inputmode="numeric"
		parse={(text) => parseTime(text, { now: new Date() })}
		isComplete={isCompleteTime}
		format={formatTimeField}
		step={onStep}
		ruleError={rangeError}
		{inputClass}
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
					? i18n.t('dateInput.openTimeWith', { time: value })
					: i18n.t('dateInput.openTime')}
				title={i18n.t('dateInput.openTime')}
				aria-haspopup="dialog"
				aria-expanded={open}
				{disabled}
				data-testid="time-picker-button"
				onclick={() => (open = !open)}
			>
				<HugeiconsIcon icon={Clock01Icon} strokeWidth={1.8} class="size-[18px]" />
			</button>
		{/snippet}
	</ParsedField>
	<PickerSurface
		bind:open
		title={label ?? i18n.t('dateInput.pickTime')}
		anchor={wrapper}
		returnFocus={button}
	>
		{#snippet children({ touch })}
			<TimePickerPanel {value} {minuteStep} {touch} onpick={pick} />
		{/snippet}
	</PickerSurface>
	{#if name}<input type="hidden" {name} {value} />{/if}
</div>
