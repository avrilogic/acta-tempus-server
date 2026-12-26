<script lang="ts">
	import type { HTMLInputAttributes, HTMLInputTypeAttribute } from 'svelte/elements';
	import { cn, type WithElementRef } from '#lib/utils.js';
	import { noFill } from '#lib/no-fill.js';

	type InputType = Exclude<HTMLInputTypeAttribute, 'file'>;

	type Props = WithElementRef<
		Omit<HTMLInputAttributes, 'type'> &
			({ type: 'file'; files?: FileList } | { type?: InputType; files?: undefined })
	>;

	let {
		ref = $bindable(null),
		value = $bindable(),
		type,
		files = $bindable(),
		class: className,
		'data-slot': dataSlot = 'input',
		...restProps
	}: Props = $props();

	// Keeps password managers out of every field except a login's (`username`,
	// `current-password`): see `$lib/no-fill.ts`. Spread after restProps.
	const fill = $derived(noFill({ type, autocomplete: restProps.autocomplete }));
</script>

{#if type === 'file'}
	<input
		bind:this={ref}
		data-slot={dataSlot}
		class={cn(
			'h-[38px] w-full min-w-0 rounded-[var(--r-3)] border border-[var(--line)] bg-white px-3 text-[15px] text-[var(--ink)] transition-[border-color,box-shadow] outline-none placeholder:text-[var(--mute)] focus:border-[var(--wine)] focus:shadow-[0_0_0_3px_rgba(43,108,176,0.10)] disabled:pointer-events-none disabled:cursor-not-allowed disabled:opacity-50',
			className
		)}
		type="file"
		bind:files
		bind:value
		{...restProps}
	/>
{:else}
	<input
		bind:this={ref}
		data-slot={dataSlot}
		class={cn(
			'h-[38px] w-full min-w-0 rounded-[var(--r-3)] border border-[var(--line)] bg-white px-3 text-[15px] text-[var(--ink)] transition-[border-color,box-shadow] outline-none placeholder:text-[var(--mute)] focus:border-[var(--wine)] focus:shadow-[0_0_0_3px_rgba(43,108,176,0.10)] disabled:pointer-events-none disabled:cursor-not-allowed disabled:opacity-50',
			className
		)}
		{type}
		bind:value
		{...restProps}
		{...fill}
	/>
{/if}
