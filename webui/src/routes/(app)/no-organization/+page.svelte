<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import AuthCard from '#lib/components/auth/AuthCard.svelte';
	import CreateOrganizationDialog from '#lib/components/CreateOrganizationDialog.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { i18n } from '#lib/i18n/index.js';
	import { leave } from '#lib/sign-out.js';

	let { data } = $props();

	let creating = $state(false);
	let link = $state('');
	let linkError = $state(false);

	/** Accepts a full join URL or the bare token. */
	function openLink(event: SubmitEvent) {
		event.preventDefault();
		const token = link.trim().split('/join/').pop()?.split(/[?#]/)[0] ?? '';
		linkError = !/^[\w-]{16,64}$/.test(token);
		if (!linkError) goto(resolve('/(app)/join/[token]', { token }));
	}
</script>

<svelte:head><title>{i18n.t('noOrg.title')} – {i18n.t('app.name')}</title></svelte:head>

<AuthCard title={i18n.t('noOrg.title')}>
	<p>{i18n.t('noOrg.body')}</p>

	{#if data.invites.length > 0}
		<div style="margin:18px 0 6px;font-weight:600">{i18n.t('noOrg.invites')}</div>
		{#each data.invites as invite (invite.id)}
			<div class="panel" style="display:flex;align-items:center;gap:10px">
				<div style="flex:1;min-width:0">
					<div style="font-weight:600">{invite.orgName}</div>
					<div class="muted">{i18n.t(`role.${invite.role}`)}</div>
				</div>
				<Button href={resolve('/(app)/join/[token]', { token: invite.token })} size="sm">
					{i18n.t('noOrg.open')}
				</Button>
			</div>
		{/each}
	{/if}

	<form onsubmit={openLink} style="margin-top:18px">
		<label for="join-link" class="muted" style="display:block;margin-bottom:6px">
			{i18n.t('noOrg.linkLabel')}
		</label>
		<div style="display:flex;gap:8px">
			<Input id="join-link" bind:value={link} placeholder="https://…/join/…" />
			<Button type="submit">{i18n.t('noOrg.go')}</Button>
		</div>
		{#if linkError}<p style="color:var(--danger);font-size:14px;margin:6px 0 0">
				{i18n.t('noOrg.linkInvalid')}
			</p>{/if}
	</form>

	<div class="actions">
		{#if data.mayCreate}
			<Button class="w-full" onclick={() => (creating = true)}>{i18n.t('org.new.title')}</Button>
		{/if}
		<a class="link" href={resolve('/(app)/profile')}>{i18n.t('noOrg.account')}</a>
		<Button variant="outline" class="w-full" onclick={leave}>
			{i18n.t('common.logout')}
		</Button>
	</div>
</AuthCard>

{#if creating}<CreateOrganizationDialog bind:open={creating} />{/if}
