<!-- One notification: icon by kind, text in the reader's language, time,
	organisation tag when it belongs to another organisation; invitations can
	be answered inline. -->
<script lang="ts">
	import { goto } from '$app/navigation';
	import { refreshAll } from '#lib/refresh.svelte.js';
	import { resolve } from '$app/paths';
	import { toast } from 'svelte-sonner';
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import {
		Clock01Icon,
		Delete02Icon,
		Edit02Icon,
		Key01Icon,
		PieChartIcon,
		UserMultipleIcon
	} from '@hugeicons/core-free-icons';
	import { Button } from '#lib/components/ui/button/index.js';
	import { i18n } from '#lib/i18n/index.js';
	import type { NotificationItem } from '#lib/notifications.js';
	import { notificationText, notificationTone, timeAgo } from '#lib/notification-text.js';
	import { notificationCenter } from '#lib/notifications.svelte.js';
	import { switchOrganization } from '#lib/org-switch.js';
	import { acceptInvite, declineInvite } from '#lib/calls/accounts.js';
	import { errorMessage } from '#lib/api.js';
	import { clearFrame } from '#lib/frame.js';

	let {
		item,
		activeOrgId,
		onOpen,
		showDelete = false
	}: {
		item: NotificationItem;
		activeOrgId: string | null;
		/** After navigating, e.g. to close the popover. */
		onOpen?: () => void;
		showDelete?: boolean;
	} = $props();

	const text = $derived.by(() => {
		void i18n.locale;
		return notificationText(item);
	});
	const tone = $derived(notificationTone(item.type));
	const ICONS = {
		account: Key01Icon,
		team: UserMultipleIcon,
		entries: Edit02Icon,
		budget: PieChartIcon,
		reminder: Clock01Icon
	};
	const isInvite = $derived(item.type === 'invite.received' && !item.readAt);
	let busy = $state(false);

	async function open() {
		if (!item.readAt) await notificationCenter.markRead([item.id]);
		if (!item.link) return;
		onOpen?.();
		if (item.orgId && item.orgId !== activeOrgId) {
			await switchOrganization(item.orgId, item.link);
		} else {
			// eslint-disable-next-line svelte/no-navigation-without-resolve -- stored internal path
			await goto(item.link);
		}
	}

	async function answer(accept: boolean, event: MouseEvent) {
		event.stopPropagation();
		busy = true;
		try {
			if (accept) {
				await acceptInvite(item.link?.split('/join/')[1] ?? '');
				onOpen?.();
				// The organisation joined is the active one now.
				clearFrame();
				await goto(resolve('/(app)'));
				await refreshAll();
			} else {
				await declineInvite(String(item.data.inviteId));
			}
			await notificationCenter.refresh();
		} catch (err) {
			toast.error(errorMessage(err, i18n.t('notifications.answerFailed')));
		} finally {
			busy = false;
		}
	}
</script>

<div
	class={['ntf', { 'ntf--unread': !item.readAt }]}
	role="button"
	tabindex="0"
	data-testid="notification"
	onclick={open}
	onkeydown={(e) => (e.key === 'Enter' || e.key === ' ') && open()}
>
	<span class="ntf__icon ntf__icon--{tone}">
		<HugeiconsIcon icon={ICONS[tone]} size={15} strokeWidth={1.9} />
	</span>
	<div class="ntf__text">
		<div class="ntf__title">{text.title}</div>
		<div class="ntf__body">{text.body}</div>
		<div class="ntf__meta">
			<span>{timeAgo(item.createdAt)}</span>
			{#if item.orgName && item.orgId !== activeOrgId}
				<span class="ntf__org">{item.orgName}</span>
			{/if}
		</div>
		{#if isInvite}
			<div class="ntf__actions">
				<Button size="sm" disabled={busy} onclick={(e: MouseEvent) => answer(true, e)}>
					{i18n.t('notifications.accept')}
				</Button>
				<Button
					size="sm"
					variant="outline"
					disabled={busy}
					onclick={(e: MouseEvent) => answer(false, e)}
				>
					{i18n.t('notifications.decline')}
				</Button>
			</div>
		{/if}
	</div>
	{#if !item.readAt}<span class="ntf__dot" aria-label={i18n.t('notifications.unread')}></span>{/if}
	{#if showDelete}
		<button
			type="button"
			class="ntf__delete"
			title={i18n.t('common.delete')}
			onclick={(e) => {
				e.stopPropagation();
				notificationCenter.remove(item.id);
			}}
		>
			<HugeiconsIcon icon={Delete02Icon} size={14} />
		</button>
	{/if}
</div>

<style>
	.ntf {
		display: flex;
		gap: 10px;
		align-items: flex-start;
		padding: 10px 12px;
		border-radius: var(--r-3, 8px);
		cursor: pointer;
		position: relative;
		text-align: left;
	}
	.ntf:hover,
	.ntf:focus-visible {
		background: var(--paper, rgba(0, 0, 0, 0.03));
		outline: none;
	}
	.ntf__icon {
		flex-shrink: 0;
		width: 28px;
		height: 28px;
		border-radius: 50%;
		display: flex;
		align-items: center;
		justify-content: center;
		background: var(--bg-sub);
		color: var(--slate);
	}
	.ntf__icon--team {
		background: color-mix(in srgb, var(--wine) 14%, transparent);
		color: var(--wine);
	}
	.ntf__icon--budget {
		background: color-mix(in srgb, #c58a12 16%, transparent);
		color: #a8720c;
	}
	.ntf__icon--account {
		background: color-mix(in srgb, var(--ink) 10%, transparent);
		color: var(--ink);
	}
	.ntf__icon--reminder {
		background: color-mix(in srgb, var(--teal) 16%, transparent);
		color: var(--teal);
	}
	.ntf__text {
		flex: 1;
		min-width: 0;
	}
	.ntf__title {
		font-size: 13px;
		font-weight: 600;
		color: var(--ink);
	}
	.ntf--unread .ntf__title {
		font-weight: 700;
	}
	.ntf__body {
		font-size: 12px;
		color: var(--slate);
		margin-top: 1px;
		line-height: 1.45;
	}
	.ntf__meta {
		display: flex;
		gap: 8px;
		align-items: center;
		margin-top: 4px;
		font-size: 11px;
		color: var(--mute);
	}
	.ntf__org {
		padding: 0 6px;
		border-radius: 999px;
		background: var(--bg-sub);
		color: var(--slate);
	}
	.ntf__actions {
		display: flex;
		gap: 6px;
		margin-top: 8px;
	}
	.ntf__dot {
		flex-shrink: 0;
		width: 8px;
		height: 8px;
		margin-top: 6px;
		border-radius: 50%;
		background: var(--wine);
	}
	.ntf__delete {
		flex-shrink: 0;
		border: none;
		background: none;
		color: var(--mute);
		cursor: pointer;
		padding: 4px;
		border-radius: 4px;
	}
	.ntf__delete:hover {
		color: var(--danger);
	}
</style>
