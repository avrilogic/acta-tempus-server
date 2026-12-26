<script lang="ts">
	import { Select as SelectPrimitive } from 'bits-ui';
	import { cn, type WithoutChild } from '#lib/utils.js';
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { UnfoldMoreIcon } from '@hugeicons/core-free-icons';

	let {
		ref = $bindable(null),
		class: className,
		children,
		size = 'default',
		...restProps
	}: WithoutChild<SelectPrimitive.TriggerProps> & {
		size?: 'sm' | 'default';
	} = $props();
</script>

<SelectPrimitive.Trigger
	bind:ref
	data-slot="select-trigger"
	data-size={size}
	class={cn(
		'flex w-full min-w-0 items-center justify-between gap-2 rounded-[var(--r-3)] border border-[var(--line)] bg-white px-3 text-[15px] whitespace-nowrap text-[var(--ink)] transition-[border-color,box-shadow] outline-none focus:border-[var(--wine)] focus:shadow-[0_0_0_3px_rgba(43,108,176,0.10)] disabled:pointer-events-none disabled:cursor-not-allowed disabled:opacity-50 data-[size=default]:h-[38px] data-[size=sm]:h-7 data-[size=sm]:px-2 data-[size=sm]:text-[12px] *:data-[slot=select-value]:line-clamp-1 *:data-[slot=select-value]:flex *:data-[slot=select-value]:items-center [&_svg]:pointer-events-none [&_svg]:shrink-0',
		className
	)}
	{...restProps}
>
	{@render children?.()}
	<HugeiconsIcon
		icon={UnfoldMoreIcon}
		strokeWidth={2}
		class="size-3.5 shrink-0 text-[var(--slate)]"
	/>
</SelectPrimitive.Trigger>
