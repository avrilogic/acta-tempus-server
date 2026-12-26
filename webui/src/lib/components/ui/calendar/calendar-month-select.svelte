<script lang="ts">
	import { Calendar as CalendarPrimitive } from 'bits-ui';
	import { i18n } from '#lib/i18n/index.js';
	import CalendarCaptionSelect from './calendar-caption-select.svelte';

	let {
		value,
		onselect,
		months,
		monthFormat
	}: Pick<CalendarPrimitive.MonthSelectProps, 'months' | 'monthFormat'> & {
		value: number;
		onselect: (month: number) => void;
	} = $props();
</script>

<CalendarPrimitive.MonthSelect {months} {monthFormat}>
	{#snippet child({ monthItems })}
		<CalendarCaptionSelect
			items={monthItems}
			{value}
			label={i18n.t('dateInput.month')}
			{onselect}
		/>
	{/snippet}
</CalendarPrimitive.MonthSelect>
