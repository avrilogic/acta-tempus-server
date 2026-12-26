<script lang="ts">
	import * as Select from '../select/index.js';

	/** Month or year in the calendar's head: `ui/select`, never the browser's own list. */
	let {
		items,
		value,
		label,
		onselect
	}: {
		items: { value: number; label: string }[];
		value: number;
		/** For screen readers. */
		label: string;
		onselect: (value: number) => void;
	} = $props();
</script>

<Select.Root type="single" value={String(value)} onValueChange={(v) => onselect(Number(v))}>
	<!-- relative: above the row of the arrows, which spans the whole head -->
	<Select.Trigger
		aria-label={label}
		class="relative h-(--cell-size) w-auto gap-1 rounded-md ps-2 pe-1 text-sm font-medium"
	>
		{items.find((item) => item.value === value)?.label ?? value}
	</Select.Trigger>
	<Select.Content>
		{#each items as item (item.value)}
			<Select.Item value={String(item.value)} label={item.label} />
		{/each}
	</Select.Content>
</Select.Root>
