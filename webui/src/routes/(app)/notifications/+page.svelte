<script lang="ts">
	import { resolve } from '$app/paths';
	import * as Tabs from '#lib/components/ui/tabs/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { listNotifications } from '#lib/calls/notifications.js';
	import NotificationRow from '#lib/components/NotificationRow.svelte';
	import { notificationCenter } from '#lib/notifications.svelte.js';
	import type { NotificationItem } from '#lib/notifications.js';
	import { i18n } from '#lib/i18n/index.js';

	let { data } = $props();

	let filter = $state<'all' | 'unread'>('all');
	let items = $state<NotificationItem[]>([]);
	let loading = $state(false);
	let exhausted = $state(false);
	const PAGE = 30;

	async function load(reset: boolean) {
		loading = true;
		try {
			const before = reset ? undefined : items.at(-1)?.createdAt;
			const next = await listNotifications({
				unreadOnly: filter === 'unread',
				before,
				limit: PAGE
			});
			items = reset ? next : [...items, ...next];
			exhausted = next.length < PAGE;
		} finally {
			loading = false;
		}
	}

	// Reload on filter change and whenever the bell's state changes (live events,
	// mark-read from a row).
	$effect(() => {
		void filter;
		void notificationCenter.unread;
		load(true);
	});
</script>

<div class="page">
	<div class="page__header">
		<div>
			<h1 class="page__title">{i18n.t('common.notifications')}</h1>
			<p class="page__sub">{i18n.t('notifications.pageSub')}</p>
		</div>
		<div style="display:flex;gap:8px">
			<Button
				variant="outline"
				disabled={notificationCenter.unread === 0}
				onclick={() => notificationCenter.markAllRead()}
			>
				{i18n.t('notifications.markAllRead')}
			</Button>
			<Button variant="ghost" href={resolve('/(app)/profile/notifications')}>
				{i18n.t('notifications.settings')}
			</Button>
		</div>
	</div>

	<Tabs.Root bind:value={filter}>
		<Tabs.List>
			<Tabs.Trigger value="all">{i18n.t('notifications.filter.all')}</Tabs.Trigger>
			<Tabs.Trigger value="unread">
				{i18n.t('notifications.filter.unread')}
				{#if notificationCenter.unread > 0}({notificationCenter.unread}){/if}
			</Tabs.Trigger>
		</Tabs.List>
	</Tabs.Root>

	<div class="card" style="margin-top:var(--s-4);padding:var(--s-2)">
		{#if items.length === 0 && !loading}
			<div class="empty">
				<p style="font-weight:600;color:var(--ink)">{i18n.t('notifications.emptyTitle')}</p>
				<p>{i18n.t('notifications.emptyBody')}</p>
			</div>
		{:else}
			{#each items as item (item.id)}
				<NotificationRow {item} activeOrgId={data.currentUser?.orgId ?? null} showDelete />
			{/each}
		{/if}
		{#if !exhausted && items.length > 0}
			<div style="text-align:center;padding:var(--s-3)">
				<Button variant="ghost" disabled={loading} onclick={() => load(false)}>
					{i18n.t('notifications.loadMore')}
				</Button>
			</div>
		{/if}
	</div>
</div>

<style>
	.empty {
		padding: 48px 16px;
		text-align: center;
		font-size: 13px;
		color: var(--slate);
	}
</style>
