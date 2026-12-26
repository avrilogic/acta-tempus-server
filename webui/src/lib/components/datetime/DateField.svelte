<!-- The typing part of a date field: `ParsedField` with the date grammar,
	the weekday at the right edge, the echo while typing and min/max. -->
<script lang="ts">
	import type { Snippet } from 'svelte';
	import { i18n } from '#lib/i18n/index.js';
	import { formatDateField, weekdayShort } from '#lib/datetime-input/format.js';
	import { isCompleteDate, parseDate, todayKey } from '#lib/datetime-input/parse.js';
	import { stepDay, stepMonth } from '#lib/datetime-input/step.js';
	import ParsedField from './ParsedField.svelte';

	let {
		value = $bindable(''),
		id,
		min,
		max,
		disabled = false,
		invalid = false,
		label,
		placeholder,
		ruleError = null,
		class: className,
		onchange,
		onkeydown,
		onopen,
		trigger
	}: {
		value?: string;
		id: string;
		min?: string | null;
		max?: string | null;
		disabled?: boolean;
		invalid?: boolean;
		label?: string;
		placeholder?: string;
		ruleError?: string | null;
		class?: string;
		onchange?: (value: string) => void;
		onkeydown?: (e: KeyboardEvent) => void;
		onopen?: () => void;
		trigger?: Snippet;
	} = $props();

	const format = (v: string) => formatDateField(v, i18n.locale);

	function step(base: string, e: KeyboardEvent): string | null {
		const bounds = { min, max, today: todayKey() };
		if (e.key === 'ArrowUp' || e.key === 'ArrowDown')
			return stepDay(base, e.key === 'ArrowUp' ? 1 : -1, bounds);
		if (e.key === 'PageUp' || e.key === 'PageDown')
			return stepMonth(base, e.key === 'PageUp' ? 1 : -1, bounds);
		return null;
	}

	const rangeError = $derived.by(() => {
		if (!value) return null;
		if (min && value < min) return i18n.t('dateInput.tooEarly', { date: format(min) });
		if (max && value > max) return i18n.t('dateInput.tooLate', { date: format(max) });
		return null;
	});
</script>

<ParsedField
	bind:value
	{id}
	{disabled}
	{invalid}
	{label}
	placeholder={placeholder ?? i18n.t('dateInput.dateFormat')}
	hint={i18n.t('dateInput.dateHint')}
	unreadableText={i18n.t('dateInput.invalidDate')}
	inputmode="decimal"
	parse={(text) => parseDate(text, { locale: i18n.locale, today: todayKey() })}
	isComplete={isCompleteDate}
	{format}
	{step}
	adornment={(v) => weekdayShort(v, i18n.locale)}
	echoOf={(v) => `${weekdayShort(v, i18n.locale)}, ${format(v)}`}
	ruleError={ruleError ?? rangeError}
	class={className}
	{onchange}
	{onkeydown}
	{onopen}
	{trigger}
/>
