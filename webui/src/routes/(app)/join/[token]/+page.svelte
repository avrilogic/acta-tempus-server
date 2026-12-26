<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { toast } from 'svelte-sonner';
	import { errorText, isStale } from '#lib/api.js';
	import { acceptInvite, declineInvite } from '#lib/calls/accounts.js';
	import AuthCard from '#lib/components/AuthCard.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { i18n } from '#lib/i18n/index.js';
	import { openOrganization } from '#lib/org-switch.js';

	let { data } = $props();

	const token = $derived(page.params.token ?? '');
	/** Why joining was refused: the invitation has changed since the page was loaded. */
	let refused = $state<string | null>(null);
	const view = $derived(refused ?? data.state);
	let busy = $state(false);

	async function join() {
		busy = true;
		try {
			await acceptInvite(token);
			await openOrganization();
		} catch (err) {
			if (isStale(err)) refused = errorText(err);
			else toast.error(errorText(err));
		} finally {
			busy = false;
		}
	}

	async function decline() {
		if (!data.inviteId) return;
		busy = true;
		try {
			await declineInvite(data.inviteId);
			await goto(resolve('/(app)'));
		} catch (err) {
			toast.error(errorText(err));
		} finally {
			busy = false;
		}
	}
</script>

<svelte:head><title>{i18n.t('join.title')} – {i18n.t('app.name')}</title></svelte:head>

<AuthCard title={data.org ? i18n.t('join.heading', { org: data.org.name }) : i18n.t('join.title')}>
	{#if data.org}
		<div class="panel" data-testid="join-details">
			<div style="display:flex;align-items:center;gap:10px">
				<span
					style="width:32px;height:32px;border-radius:8px;display:flex;align-items:center;justify-content:center;font-weight:700;color:#fff;background:{data
						.org.color}"
				>
					{data.org.name.slice(0, 1).toUpperCase()}
				</span>
				<div style="flex:1;min-width:0">
					<div style="font-weight:600;color:#fff">{data.org.name}</div>
					{#if data.inviter}
						<div class="muted">{i18n.t('join.invitedBy', { name: data.inviter })}</div>
					{/if}
				</div>
				<Badge variant="secondary">{i18n.t(`role.${data.role}`)}</Badge>
			</div>
		</div>
	{/if}

	{#if view === 'open'}
		{#if data.user}
			<p>{i18n.t('join.asUser', { name: data.user.name, email: data.user.email })}</p>
			<div class="actions">
				<Button class="w-full" disabled={busy} onclick={join}>{i18n.t('join.join')}</Button>
				{#if data.inviteId}
					<Button variant="ghost" class="w-full text-white/70" disabled={busy} onclick={decline}>
						{i18n.t('join.decline')}
					</Button>
				{/if}
			</div>
		{:else}
			<p>
				{data.email
					? i18n.t('join.loggedOutEmail', { email: data.email })
					: i18n.t('join.loggedOut')}
			</p>
			<div class="actions">
				<Button href="{resolve('/(app)/login')}?redirectTo=/join/{token}" class="w-full">
					{i18n.t('join.loginAndJoin')}
				</Button>
				<Button
					href="{resolve('/(app)/register')}?invite={token}"
					variant="outline"
					class="w-full border-white/20 bg-transparent text-white hover:bg-white/10"
				>
					{i18n.t('join.registerAndJoin')}
				</Button>
			</div>
		{/if}
	{:else if view === 'member'}
		<p>{i18n.t('join.alreadyMember')}</p>
		<div class="actions">
			<Button class="w-full" disabled={busy} onclick={join}>{i18n.t('join.switchTo')}</Button>
		</div>
	{:else}
		<p data-testid="join-error">{i18n.t(`join.error.${view}`)}</p>
		<div class="actions">
			<Button
				href={resolve('/(app)')}
				variant="outline"
				class="w-full border-white/20 bg-transparent text-white hover:bg-white/10"
			>
				{i18n.t('join.toApp')}
			</Button>
		</div>
	{/if}
</AuthCard>
