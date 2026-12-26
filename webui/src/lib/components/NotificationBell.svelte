<!-- The bell in the top bar: unread count, latest notifications in a popover
	(docu/feat/collaboration N1). -->
<script lang="ts">
	import { resolve } from '$app/paths';
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { Notification03Icon, Settings02Icon } from '@hugeicons/core-free-icons';
	import * as Popover from '#lib/components/ui/popover/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import NotificationRow from './NotificationRow.svelte';
	import { notificationCenter } from '#lib/notifications.svelte.js';
	import { i18n } from '#lib/i18n/index.js';

	let { activeOrgId }: { activeOrgId: string | null } = $props();

	let open = $state(false);

	$effect(() => {
		if (open) notificationCenter.load();
	});
</script>

<Popover.Root bind:open>
	<Popover.Trigger>
		{#snippet child({ props })}
			<button
				{...props}
				type="button"
				class="btn btn--icon btn--ghost bell"
				style="width:38px;height:38px"
				title={i18n.t('common.notifications')}
				aria-label={notificationCenter.unread > 0
					? i18n.t('notifications.bellUnread', { n: notificationCenter.unread })
					: i18n.t('common.notifications')}
				data-testid="notification-bell"
			>
				<HugeiconsIcon icon={Notification03Icon} size={17} strokeWidth={1.9} />
				{#if notificationCenter.unread > 0}
					<span class="bell__badge" data-testid="notification-count">
						{notificationCenter.unread > 99 ? '99+' : notificationCenter.unread}
					</span>
				{/if}
			</button>
		{/snippet}
	</Popover.Trigger>
	<Popover.Content align="end" class="w-[min(380px,calc(100vw-24px))] gap-0 p-0">
		<div class="bell__hd">
			<strong>{i18n.t('common.notifications')}</strong>
			<div style="display:flex;gap:4px;align-items:center">
				{#if notificationCenter.unread > 0}
					<Button variant="ghost" size="sm" onclick={() => notificationCenter.markAllRead()}>
						{i18n.t('notifications.markAllRead')}
					</Button>
				{/if}
				<a
					href={resolve('/(app)/profile/notifications')}
					class="btn btn--icon btn--ghost btn--sm"
					title={i18n.t('notifications.settings')}
					onclick={() => (open = false)}
				>
					<HugeiconsIcon icon={Settings02Icon} size={15} />
				</a>
			</div>
		</div>
		<div class="bell__list">
			{#if notificationCenter.loading && !notificationCenter.loaded}
				<p class="bell__empty">{i18n.t('common.loading')}</p>
			{:else if notificationCenter.items.length === 0}
				<div class="bell__empty">
					<p style="font-weight:600;color:var(--ink)">{i18n.t('notifications.emptyTitle')}</p>
					<p>{i18n.t('notifications.emptyBody')}</p>
				</div>
			{:else}
				{#each notificationCenter.items as item (item.id)}
					<NotificationRow {item} {activeOrgId} onOpen={() => (open = false)} />
				{/each}
			{/if}
		</div>
		<a href={resolve('/(app)/notifications')} class="bell__all" onclick={() => (open = false)}>
			{i18n.t('notifications.showAll')}
		</a>
	</Popover.Content>
</Popover.Root>

<style>
	.bell {
		position: relative;
	}
	.bell__badge {
		position: absolute;
		top: 3px;
		right: 2px;
		min-width: 17px;
		height: 17px;
		padding: 0 4px;
		border-radius: 999px;
		background: var(--danger, #c0392b);
		color: #fff;
		font-size: 10px;
		font-weight: 700;
		line-height: 17px;
		text-align: center;
	}
	.bell__hd {
		display: flex;
		align-items: center;
		justify-content: space-between;
		padding: 10px 12px;
		border-bottom: 1px solid var(--line);
		font-size: 13px;
		color: var(--ink);
	}
	.bell__list {
		max-height: min(440px, 60vh);
		overflow-y: auto;
		padding: 4px;
	}
	.bell__empty {
		padding: 28px 16px;
		text-align: center;
		font-size: 12px;
		color: var(--slate);
	}
	.bell__all {
		display: block;
		padding: 10px;
		text-align: center;
		font-size: 12px;
		font-weight: 600;
		color: var(--wine);
		border-top: 1px solid var(--line);
		text-decoration: none;
	}
	.bell__all:hover {
		background: var(--paper);
	}
</style>
