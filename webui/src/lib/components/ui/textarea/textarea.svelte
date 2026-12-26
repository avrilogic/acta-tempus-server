<script lang="ts">
	import { cn, type WithElementRef, type WithoutChildren } from '#lib/utils.js';
	import type { HTMLTextareaAttributes } from 'svelte/elements';

	let {
		ref = $bindable(null),
		value = $bindable(),
		class: className,
		'data-slot': dataSlot = 'textarea',
		...restProps
	}: WithoutChildren<WithElementRef<HTMLTextareaAttributes>> = $props();
</script>

<textarea
	bind:this={ref}
	data-slot={dataSlot}
	class={cn(
		'resize-vertical min-h-[80px] w-full rounded-[var(--r-3)] border border-[var(--line)] bg-white px-3 py-2 text-[15px] leading-[1.5] text-[var(--ink)] transition-[border-color,box-shadow] outline-none placeholder:text-[var(--mute)] focus:border-[var(--wine)] focus:shadow-[0_0_0_3px_rgba(43,108,176,0.10)] disabled:cursor-not-allowed disabled:opacity-50',
		className
	)}
	bind:value
	{...restProps}></textarea>
