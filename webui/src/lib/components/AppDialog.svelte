<script lang="ts">
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import { cn } from '#lib/utils.js';
	import type { Snippet } from 'svelte';

	let {
		open = $bindable(false),
		onOpenChange,
		title,
		description,
		header,
		titleContent,
		maxWidth = 'sm:max-w-lg',
		showCloseButton = true,
		wrapBody = true,
		children,
		footer,
		contentClass = '',
		bodyClass = '',
		footerClass = ''
	}: {
		open?: boolean;
		onOpenChange?: (open: boolean) => void;
		title?: string;
		description?: string;
		header?: Snippet;
		/** Custom title row (replaces plain `title` string). */
		titleContent?: Snippet;
		maxWidth?: string;
		showCloseButton?: boolean;
		/** When false, children render without body wrapper (e.g. form spanning body + footer). */
		wrapBody?: boolean;
		children: Snippet;
		footer?: Snippet;
		contentClass?: string;
		bodyClass?: string;
		footerClass?: string;
	} = $props();

	function handleOpenChange(next: boolean) {
		open = next;
		onOpenChange?.(next);
	}
</script>

<Dialog.Root bind:open onOpenChange={handleOpenChange}>
	<Dialog.Content
		class={cn('app-dialog !flex !flex-col gap-0 p-0', maxWidth, contentClass)}
		{showCloseButton}
	>
		{#if header}
			<div
				class="app-dialog__header-custom shrink-0 border-b border-[var(--line)] px-6 pt-5 pr-14 pb-4"
			>
				{@render header()}
			</div>
		{:else if titleContent}
			<Dialog.Header class="shrink-0 gap-1 border-b border-[var(--line)] px-6 pt-5 pr-14 pb-4">
				{@render titleContent()}
			</Dialog.Header>
		{:else if title}
			<Dialog.Header class="shrink-0 gap-1 border-b border-[var(--line)] px-6 pt-5 pr-14 pb-4">
				<Dialog.Title class="text-base font-bold text-[var(--ink)]">{title}</Dialog.Title>
				{#if description}
					<Dialog.Description class="text-[var(--slate)]">{description}</Dialog.Description>
				{/if}
			</Dialog.Header>
		{/if}

		{#if wrapBody}
			<div class={cn('app-dialog__body', bodyClass)}>
				{@render children()}
			</div>
		{:else}
			{@render children()}
		{/if}

		{#if footer}
			<Dialog.Footer class={cn('app-dialog__footer shrink-0 gap-3 sm:justify-end', footerClass)}>
				{@render footer()}
			</Dialog.Footer>
		{/if}
	</Dialog.Content>
</Dialog.Root>

<style>
	:global(.app-dialog) {
		max-height: 90vh;
		overflow: hidden;
	}

	:global(.app-dialog [data-slot='dialog-close'] button) {
		top: 0.875rem;
		right: 0.875rem;
	}

	:global(.app-dialog__footer) {
		margin-top: 0;
		padding: var(--s-4) var(--s-6) var(--s-5);
		border-top: 1px solid var(--line);
		background: var(--paper, var(--surface, #fafafa));
		border-radius: 0 0 var(--r-3) var(--r-3);
	}

	:global(.app-dialog__body) {
		padding: var(--s-5) var(--s-6);
		overflow: auto;
		min-height: 0;
		flex: 1 1 auto;
	}

	:global(.app-dialog__form) {
		display: flex;
		flex-direction: column;
		flex: 1 1 auto;
		min-height: 0;
		overflow: hidden;
	}

	:global(.app-dialog__form .app-dialog__body) {
		flex: 1 1 auto;
	}

	:global(.app-dialog__form .app-dialog__footer) {
		flex-shrink: 0;
	}
</style>
