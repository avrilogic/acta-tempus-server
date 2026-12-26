<script lang="ts">
	import { goto } from '$app/navigation';
	import { refreshAll } from '#lib/refresh.svelte.js';
	import { resolve } from '$app/paths';
	import { toast } from 'svelte-sonner';
	import CreateOrganizationDialog from '#lib/components/CreateOrganizationDialog.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import { confirmDialog } from '#lib/confirm.svelte.js';
	import { openOrganization, switchOrganization } from '#lib/org-switch.js';
	import { errorMessage } from '#lib/api.js';
	import { acceptInvite, declineInvite, leaveOrg } from '#lib/calls/accounts.js';
	import { i18n } from '#lib/i18n/index.js';

	let { data } = $props();

	const activeOrgId = $derived(data.currentUser?.orgId ?? null);
	let busy = $state<string | null>(null);
	let creating = $state(false);

	function orgLabel(m: { kind: string; name: string }) {
		return m.kind === 'personal' ? i18n.t('userMenu.personalWorkspace') : m.name;
	}

	async function leave(orgId: string, name: string) {
		const ok = await confirmDialog({
			title: i18n.t('orgs.leaveConfirm', { org: name }),
			description: i18n.t('orgs.leaveConfirmBody'),
			confirmLabel: i18n.t('orgs.leave')
		});
		if (!ok) return;
		busy = orgId;
		try {
			await leaveOrg(orgId);
			toast.success(i18n.t('orgs.left', { org: name }));
			await refreshAll();
		} catch (err) {
			toast.error(errorMessage(err, i18n.t('orgs.leaveFailed')));
		} finally {
			busy = null;
		}
	}

	async function answer(invite: { id: string; token: string }, accept: boolean) {
		busy = invite.id;
		try {
			if (accept) {
				await acceptInvite(invite.token);
				await openOrganization();
			} else {
				await declineInvite(invite.id);
				await refreshAll();
			}
		} catch (err) {
			toast.error(errorMessage(err, i18n.t('notifications.answerFailed')));
		} finally {
			busy = null;
		}
	}

	let link = $state('');
	let linkError = $state(false);
	function openLink(event: SubmitEvent) {
		event.preventDefault();
		const token = link.trim().split('/join/').pop()?.split(/[?#]/)[0] ?? '';
		linkError = !/^[\w-]{16,64}$/.test(token);
		if (!linkError) goto(resolve('/(app)/join/[token]', { token }));
	}
</script>

<div class="orgs">
	<section class="card">
		<div class="card__hd">
			<div>
				<h3 class="card__title">{i18n.t('orgs.title')}</h3>
				<p class="card__sub">{i18n.t('orgs.subtitle')}</p>
			</div>
			{#if data.mayCreate || data.currentUser?.isSuperadmin}
				<Button variant="outline" onclick={() => (creating = true)}>
					{i18n.t('org.new.title')}
				</Button>
			{/if}
		</div>
		{#if data.memberships.length === 0}
			<p class="orgs__empty">{i18n.t('orgs.none')}</p>
		{:else}
			<ul class="orgs__list">
				{#each data.memberships as m (m.orgId)}
					<li class="orgs__item" data-testid="membership">
						<span class="orgs__mark" style="background:{m.primaryColor}">
							{orgLabel(m).slice(0, 1).toUpperCase()}
						</span>
						<div class="orgs__who">
							<div class="orgs__name">{orgLabel(m)}</div>
							<div class="orgs__meta">
								<Badge variant="secondary">{i18n.t(`role.${m.role}`)}</Badge>
								{#if m.orgId === activeOrgId}
									<Badge>{i18n.t('orgs.active')}</Badge>
								{/if}
							</div>
						</div>
						<div class="orgs__actions">
							{#if m.orgId !== activeOrgId}
								<Button
									size="sm"
									variant="outline"
									disabled={busy !== null}
									onclick={() => switchOrganization(m.orgId)}
								>
									{i18n.t('orgs.switch')}
								</Button>
							{/if}
							{#if m.kind !== 'personal'}
								<Button
									size="sm"
									variant="ghost"
									class="text-[var(--danger)]"
									disabled={busy !== null}
									onclick={() => leave(m.orgId, m.name)}
								>
									{i18n.t('orgs.leave')}
								</Button>
							{/if}
						</div>
					</li>
				{/each}
			</ul>
		{/if}
	</section>

	{#if data.invites.length > 0}
		<section class="card">
			<div class="card__hd">
				<h3 class="card__title">{i18n.t('noOrg.invites')}</h3>
			</div>
			<ul class="orgs__list">
				{#each data.invites as invite (invite.id)}
					<li class="orgs__item" data-testid="pending-invite">
						<div class="orgs__who">
							<div class="orgs__name">{invite.orgName}</div>
							<div class="orgs__meta">
								<Badge variant="secondary">{i18n.t(`role.${invite.role}`)}</Badge>
							</div>
						</div>
						<div class="orgs__actions">
							<Button size="sm" disabled={busy !== null} onclick={() => answer(invite, true)}>
								{i18n.t('notifications.accept')}
							</Button>
							<Button
								size="sm"
								variant="outline"
								disabled={busy !== null}
								onclick={() => answer(invite, false)}
							>
								{i18n.t('notifications.decline')}
							</Button>
						</div>
					</li>
				{/each}
			</ul>
		</section>
	{/if}

	<section class="card">
		<div class="card__hd">
			<div>
				<h3 class="card__title">{i18n.t('orgs.joinTitle')}</h3>
				<p class="card__sub">{i18n.t('orgs.joinSub')}</p>
			</div>
		</div>
		<form onsubmit={openLink} class="orgs__join">
			<Label for="join-link">{i18n.t('noOrg.linkLabel')}</Label>
			<div style="display:flex;gap:8px">
				<Input id="join-link" bind:value={link} placeholder="https://…/join/…" />
				<Button type="submit">{i18n.t('noOrg.go')}</Button>
			</div>
			{#if linkError}<p class="orgs__error">{i18n.t('noOrg.linkInvalid')}</p>{/if}
		</form>
	</section>
</div>

{#if creating}<CreateOrganizationDialog bind:open={creating} />{/if}

<style>
	.orgs {
		display: flex;
		flex-direction: column;
		gap: var(--s-5);
		max-width: 760px;
	}
	.orgs__list {
		list-style: none;
		margin: 0;
		padding: var(--s-2) var(--s-4) var(--s-4);
		display: flex;
		flex-direction: column;
	}
	.orgs__item {
		display: flex;
		align-items: center;
		gap: var(--s-3);
		padding: var(--s-3) 0;
		border-bottom: 1px solid var(--line);
		flex-wrap: wrap;
	}
	.orgs__item:last-child {
		border-bottom: none;
	}
	.orgs__mark {
		width: 34px;
		height: 34px;
		border-radius: 8px;
		color: #fff;
		font-weight: 700;
		display: flex;
		align-items: center;
		justify-content: center;
		flex-shrink: 0;
	}
	.orgs__who {
		flex: 1;
		min-width: 160px;
	}
	.orgs__name {
		font-weight: 600;
		color: var(--ink);
	}
	.orgs__meta {
		display: flex;
		gap: 6px;
		margin-top: 4px;
	}
	.orgs__actions {
		display: flex;
		gap: 6px;
	}
	.orgs__empty {
		padding: var(--s-4) var(--s-5);
		color: var(--slate);
		font-size: 13px;
	}
	.orgs__join {
		padding: var(--s-2) var(--s-5) var(--s-5);
		display: flex;
		flex-direction: column;
		gap: 6px;
	}
	.orgs__error {
		color: var(--danger);
		font-size: 12px;
		margin: 0;
	}
</style>
