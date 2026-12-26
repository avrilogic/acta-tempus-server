<script lang="ts">
	import { Calendar as CalendarPrimitive } from 'bits-ui';
	import { i18n } from '#lib/i18n/index.js';
	import CalendarCaptionSelect from './calendar-caption-select.svelte';

	let {
		value,
		onselect,
		years,
		yearFormat
	}: Pick<CalendarPrimitive.YearSelectProps, 'years' | 'yearFormat'> & {
		value: number;
		onselect: (year: number) => void;
	} = $props();
</script>

<CalendarPrimitive.YearSelect {years} {yearFormat}>
	{#snippet child({ yearItems })}
		<CalendarCaptionSelect items={yearItems} {value} label={i18n.t('dateInput.year')} {onselect} />
	{/snippet}
</CalendarPrimitive.YearSelect>
