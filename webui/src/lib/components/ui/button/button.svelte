<script lang="ts" module>
	import { cn, type WithElementRef } from '#lib/utils.js';
	import type { HTMLAnchorAttributes, HTMLButtonAttributes } from 'svelte/elements';
	import { type VariantProps, tv } from 'tailwind-variants';

	export const buttonVariants = tv({
		base: 'rounded-[var(--r-3)] border border-transparent font-semibold text-[13px] leading-none gap-2 group/button inline-flex shrink-0 items-center justify-center whitespace-nowrap transition-all outline-none select-none disabled:pointer-events-none disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0 cursor-pointer hover:-translate-y-px active:translate-y-0',
		variants: {
			variant: {
				default:
					'bg-primary text-primary-foreground hover:bg-[var(--wine-deep)] hover:shadow-[var(--shadow-sm)]',
				outline: 'bg-white border-border hover:border-[var(--line-strong)]',
				secondary: 'bg-secondary text-secondary-foreground hover:bg-secondary/80',
				ghost: 'bg-white border-border hover:border-[var(--line-strong)]',
				destructive: 'bg-destructive/10 hover:bg-destructive/20 text-destructive',
				link: 'text-primary underline-offset-4 hover:underline px-2 h-8 translate-y-0 hover:translate-y-0'
			},
			size: {
				default: "h-[38px] px-4 [&_svg:not([class*='size-'])]:size-4",
				xs: 'h-[28px] px-3 text-[12px]',
				sm: "h-[30px] px-3 text-[12px] [&_svg:not([class*='size-'])]:size-3.5",
				lg: 'h-[44px] px-5 text-[15px]',
				icon: "size-[38px] px-0 [&_svg:not([class*='size-'])]:size-4",
				'icon-sm': "size-[30px] px-0 [&_svg:not([class*='size-'])]:size-3.5",
				'icon-xs': "size-[28px] px-0 rounded-sm [&_svg:not([class*='size-'])]:size-3",
				'icon-lg': "size-[44px] px-0 [&_svg:not([class*='size-'])]:size-4"
			}
		},
		defaultVariants: {
			variant: 'default',
			size: 'default'
		}
	});

	export type ButtonVariant = VariantProps<typeof buttonVariants>['variant'];
	export type ButtonSize = VariantProps<typeof buttonVariants>['size'];

	export type ButtonProps = WithElementRef<HTMLButtonAttributes> &
		WithElementRef<HTMLAnchorAttributes> & {
			variant?: ButtonVariant;
			size?: ButtonSize;
		};
</script>

<script lang="ts">
	let {
		class: className,
		variant = 'default',
		size = 'default',
		ref = $bindable(null),
		href = undefined,
		type = 'button',
		disabled,
		children,
		...restProps
	}: ButtonProps = $props();
</script>

{#if href}
	<!-- href comes from the caller, already resolved there; a resolve() here would touch it a second time. -->
	<!-- eslint-disable svelte/no-navigation-without-resolve -->
	<a
		bind:this={ref}
		data-slot="button"
		class={cn(buttonVariants({ variant, size }), className)}
		href={disabled ? undefined : href}
		aria-disabled={disabled}
		role={disabled ? 'link' : undefined}
		tabindex={disabled ? -1 : undefined}
		{...restProps}
	>
		{@render children?.()}
	</a>
	<!-- eslint-enable svelte/no-navigation-without-resolve -->
{:else}
	<button
		bind:this={ref}
		data-slot="button"
		class={cn(buttonVariants({ variant, size }), className)}
		{type}
		{disabled}
		{...restProps}
	>
		{@render children?.()}
	</button>
{/if}
