<!-- Where a picker opens (specs/011 D6): a popover next to the field on the
	desktop, a sheet from the bottom on a phone. The field renders its own
	button(s) and opens the surface through `open`; the focus goes to the
	element marked `data-picker-focus` (or the calendar's focusable day) and
	back to `returnFocus` when it closes. -->
<script lang="ts">
	import type { Snippet } from 'svelte';
	import { tick } from 'svelte';
	import * as Popover from '#lib/components/ui/popover/index.js';
	import * as Drawer from '#lib/components/ui/drawer/index.js';
	import { IsMobile } from '#lib/hooks/is-mobile.svelte.js';
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { Cancel01Icon } from '@hugeicons/core-free-icons';
	import { i18n } from '#lib/i18n/index.js';

	let {
		open = $bindable(false),
		title,
		anchor,
		returnFocus,
		children,
		footer
	}: {
		open?: boolean;
		/** Name of the dialog (and the sheet's visible title). */
		title: string;
		/** Element the popover is placed at (the field). */
		anchor: HTMLElement | null;
		/** Element that gets the focus back (the button that opened it). */
		returnFocus: HTMLElement | null;
		children: Snippet<[{ touch: boolean }]>;
		footer?: Snippet<[{ touch: boolean }]>;
	} = $props();

	const mobile = new IsMobile();
	let content = $state<HTMLElement | null>(null);

	async function focusInside() {
		await tick();
		requestAnimationFrame(() => {
			const target =
				content?.querySelector<HTMLElement>('[data-picker-focus]') ??
				content?.querySelector<HTMLElement>('[data-bits-day][data-focused]') ??
				content?.querySelector<HTMLElement>('button:not([disabled]), [tabindex="0"]');
			target?.focus();
		});
	}

	function onOpenAutoFocus(e: Event) {
		e.preventDefault();
		focusInside();
	}

	/** What a click outside landed on, to get the focus once the picker is gone. */
	let clickedOutside: HTMLElement | null = null;
	const FOCUSABLE =
		'input, textarea, select, button, a[href], [tabindex]:not([tabindex="-1"]), [contenteditable="true"]';

	/**
	 * The picker is a modal dialog (focus stays inside, WAI-ARIA APG). It
	 * closes on Escape, a choice or a click outside; the focus then goes back
	 * to the button, or to the field the click outside landed on.
	 */
	function onCloseAutoFocus(e: Event) {
		e.preventDefault();
		const next = clickedOutside;
		clickedOutside = null;
		setTimeout(() => (next?.isConnected ? next : returnFocus)?.focus());
	}

	/** A click on the field's own button toggles; do not close first and reopen. */
	function onInteractOutside(e: PointerEvent | FocusEvent | Event) {
		const target = e.target as HTMLElement | null;
		if (target && returnFocus?.contains(target)) {
			e.preventDefault();
			return;
		}
		clickedOutside = target?.closest<HTMLElement>(FOCUSABLE) ?? null;
	}
</script>

{#if mobile.current}
	<Drawer.Root bind:open>
		<Drawer.Content
			bind:ref={content}
			class="dt-sheet"
			aria-label={title}
			{onOpenAutoFocus}
			{onCloseAutoFocus}
			data-testid="date-picker-sheet"
		>
			<Drawer.Header class="flex-row items-center justify-between pb-1">
				<Drawer.Title class="text-base font-bold text-[var(--ink)]">{title}</Drawer.Title>
				<Drawer.Close
					class="dt-sheet__close"
					aria-label={i18n.t('common.close')}
					title={i18n.t('common.close')}
				>
					<HugeiconsIcon icon={Cancel01Icon} strokeWidth={2} class="size-5" />
				</Drawer.Close>
			</Drawer.Header>
			<div class="flex justify-center px-2">
				{@render children({ touch: true })}
			</div>
			{#if footer}
				<Drawer.Footer class="flex-row flex-wrap justify-center gap-2 pt-2">
					{@render footer({ touch: true })}
				</Drawer.Footer>
			{/if}
		</Drawer.Content>
	</Drawer.Root>
{:else}
	<Popover.Root bind:open>
		<Popover.Content
			bind:ref={content}
			customAnchor={anchor}
			align="start"
			class="dt-popover max-h-(--bits-popover-content-available-height) w-auto gap-0 overflow-y-auto p-0 text-sm"
			aria-label={title}
			{onOpenAutoFocus}
			{onCloseAutoFocus}
			{onInteractOutside}
			data-testid="date-picker-popover"
		>
			{@render children({ touch: false })}
			{#if footer}
				<div class="flex flex-wrap justify-end gap-2 border-t border-[var(--line)] px-3 py-2">
					{@render footer({ touch: false })}
				</div>
			{/if}
		</Popover.Content>
	</Popover.Root>
{/if}

<style>
	:global(.dt-sheet__close) {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		width: 44px;
		height: 44px;
		margin: -8px -8px -8px 0;
		border-radius: var(--r-3);
		color: var(--slate);
	}
	:global(.dt-sheet__close:focus-visible) {
		outline: 2px solid var(--wine);
		outline-offset: -2px;
	}
</style>
