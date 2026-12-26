<!-- Searchable project picker (shadcn Popover + Command), grouped by customer
	(docu/feat/collaboration S3). Replaces the hand-made dropdowns. -->
<script lang="ts">
	import type { Snippet } from 'svelte';
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { UnfoldMoreIcon } from '@hugeicons/core-free-icons';
	import * as Popover from '#lib/components/ui/popover/index.js';
	import * as Command from '#lib/components/ui/command/index.js';
	import { i18n } from '#lib/i18n/index.js';

	type ProjectLike = { id: string; title: string; customerId: string | null };
	type CustomerLike = { id: string; name: string; color: string; initials: string };

	let {
		projects,
		customers,
		value = $bindable(null),
		onSelect,
		id,
		placeholder,
		internalLabel,
		invalid = false,
		align = 'start',
		trigger,
		footer
	}: {
		projects: ProjectLike[];
		customers: CustomerLike[];
		value?: string | null;
		onSelect?: (projectId: string) => void;
		id?: string;
		placeholder?: string;
		/** Group name of projects without customer (e.g. the organisation). */
		internalLabel?: string;
		invalid?: boolean;
		align?: 'start' | 'end' | 'center';
		/** Custom trigger; receives the props to spread onto it. */
		trigger?: Snippet<[{ props: Record<string, unknown>; open: boolean }]>;
		/** Below the list, e.g. "switch with details" in the header timer (specs/012). */
		footer?: Snippet<[{ close: () => void }]>;
	} = $props();

	let open = $state(false);

	const internal = $derived(internalLabel ?? i18n.t('common.internal'));
	const customerOf = (p: ProjectLike) =>
		p.customerId ? (customers.find((c) => c.id === p.customerId) ?? null) : null;

	const groups = $derived.by(() => {
		const map = new Map<string, ProjectLike[]>();
		for (const p of projects) {
			const key = customerOf(p)?.name ?? internal;
			map.set(key, [...(map.get(key) ?? []), p]);
		}
		return [...map.entries()];
	});

	const selected = $derived(projects.find((p) => p.id === value) ?? null);
	const selectedCustomer = $derived(selected ? customerOf(selected) : null);

	function choose(projectId: string) {
		value = projectId;
		open = false;
		onSelect?.(projectId);
	}
</script>

<Popover.Root bind:open>
	<Popover.Trigger>
		{#snippet child({ props })}
			{#if trigger}
				{@render trigger({ props, open })}
			{:else}
				<button
					{...props}
					{id}
					type="button"
					class={['combo-trigger', { 'combo-trigger--invalid': invalid }]}
					role="combobox"
					aria-expanded={open}
				>
					{#if selected}
						<span class="avatar-box sm" style="background:{selectedCustomer?.color ?? '#2B6CB0'}">
							{selectedCustomer?.initials ?? 'IN'}
						</span>
						<span class="combo-trigger__label">{selected.title}</span>
					{:else}
						<span class="combo-trigger__placeholder">
							{placeholder ?? i18n.t('entry.pickProject')}
						</span>
					{/if}
					<HugeiconsIcon icon={UnfoldMoreIcon} size={14} class="combo-trigger__chev" />
				</button>
			{/if}
		{/snippet}
	</Popover.Trigger>
	<Popover.Content {align} class="w-[min(360px,calc(100vw-24px))] p-0">
		<Command.Root>
			<Command.Input placeholder={i18n.t('entry.searchProject')} />
			<Command.List class="max-h-72">
				<Command.Empty>{i18n.t('entry.noResults')}</Command.Empty>
				{#each groups as [group, items] (group)}
					<Command.Group heading={group}>
						{#each items as p (p.id)}
							{const c = $derived(customerOf(p))}
							<Command.Item
								value={`${p.title} ${c?.name ?? internal} ${p.id}`}
								onSelect={() => choose(p.id)}
								data-checked={p.id === value}
								data-testid="project-option"
							>
								<span class="avatar-box sm" style="background:{c?.color ?? '#2B6CB0'}">
									{c?.initials ?? 'IN'}
								</span>
								<span class="truncate font-semibold">{p.title}</span>
							</Command.Item>
						{/each}
					</Command.Group>
				{/each}
			</Command.List>
		</Command.Root>
		{#if footer}
			<div class="combo-footer">{@render footer({ close: () => (open = false) })}</div>
		{/if}
	</Popover.Content>
</Popover.Root>

<style>
	.combo-footer {
		border-top: 1px solid var(--line);
		padding: 4px;
	}

	.combo-trigger {
		height: 38px;
		width: 100%;
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 0 12px;
		border: 1px solid var(--line);
		border-radius: var(--r-3);
		background: var(--white);
		text-align: left;
		cursor: pointer;
	}
	.combo-trigger:focus-visible {
		outline: 2px solid var(--wine);
		outline-offset: 1px;
	}
	.combo-trigger--invalid {
		border-color: var(--danger);
	}
	.combo-trigger__label {
		flex: 1;
		min-width: 0;
		font-weight: 600;
		font-size: 14px;
		color: var(--ink);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.combo-trigger__placeholder {
		flex: 1;
		color: var(--mute);
		font-size: 14px;
	}
	.combo-trigger :global(.combo-trigger__chev) {
		color: var(--slate);
		flex-shrink: 0;
	}
</style>
