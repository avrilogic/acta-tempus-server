<!-- /profile: deletes the own account (specs/026). Says first what goes along, what
	an organisation keeps, and what stands in the way. -->
<script lang="ts">
	import * as v from 'valibot';
	import { resolve } from '$app/paths';
	import {
		deleteAccount,
		previewDeletion,
		type DeletionOrg,
		type Farewell
	} from '#lib/calls/accounts.js';
	import { errorText } from '#lib/api.js';
	import AppDialog from '#lib/components/AppDialog.svelte';
	import FormInput from '#lib/components/FormInput.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { createForm } from '#lib/form.js';
	import { i18n } from '#lib/i18n/index.js';

	/** An account without a password is not asked: its sign-in must be fresh. */
	let { hasPassword }: { hasPassword: boolean } = $props();

	let open = $state(false);
	let farewell = $state.raw<Farewell | null>(null);
	let error = $state('');

	const blocked = $derived(
		!!farewell && (farewell.blocked.length > 0 || farewell.lastSuperadmin || farewell.running)
	);

	async function look() {
		try {
			farewell = await previewDeletion();
		} catch (err) {
			error = errorText(err);
		}
	}

	function start() {
		farewell = null;
		error = '';
		deleteForm.reset();
		open = true;
		void look();
	}

	const deleteForm = createForm(
		v.object({
			password: v.pipe(
				v.string(),
				v.check((typed) => !hasPassword || typed !== '', 'validation.passwordRequired')
			)
		}),
		{ password: '' },
		async ({ password }) => {
			error = '';
			await deleteAccount(password, farewell!);
			// A new page: nothing of the account stays in memory.
			location.assign(`${resolve('/(app)/login')}?deleted=1`);
		},
		{
			id: 'delete-account',
			failed(message) {
				error = message;
				// What stands in the way or goes along may be something else by now.
				void look();
			}
		}
	);
	const { form, enhance, submitting } = deleteForm;
</script>

{#snippet places(list: DeletionOrg[])}
	<ul>
		{#each list as org (org.id)}
			<li>{org.personal ? i18n.t('userMenu.personalWorkspace') : org.name}</li>
		{/each}
	</ul>
{/snippet}

<div class="card" data-testid="delete-account">
	<div class="card__hd">
		<div>
			<h3 class="card__title">{i18n.t('deleteAccount.title')}</h3>
			<p class="card__sub">{i18n.t('deleteAccount.sub')}</p>
		</div>
	</div>
	<div class="form-actions">
		<Button variant="destructive" onclick={start}>{i18n.t('deleteAccount.open')}</Button>
	</div>
</div>

<AppDialog bind:open title={i18n.t('deleteAccount.title')} maxWidth="sm:max-w-md" wrapBody={false}>
	<form method="POST" class="app-dialog__form" {@attach enhance}>
		<div class="app-dialog__body body">
			{#if error}
				<div class="alert alert--danger" role="alert">{error}</div>
			{/if}
			{#if !farewell}
				{#if !error}<p>{i18n.t('common.loading')}</p>{/if}
			{:else if blocked}
				{#if farewell.blocked.length > 0}
					<p>{i18n.t('deleteAccount.blocked')}</p>
					{@render places(farewell.blocked)}
				{/if}
				{#if farewell.lastSuperadmin}<p>{i18n.t('deleteAccount.lastSuperadmin')}</p>{/if}
				{#if farewell.running}<p>{i18n.t('deleteAccount.running')}</p>{/if}
			{:else}
				<p>{i18n.t('deleteAccount.what')}</p>
				{#if farewell.deleted.length > 0}
					<div data-testid="deleted-orgs">
						<h4>{i18n.t('deleteAccount.deleted')}</h4>
						{@render places(farewell.deleted)}
					</div>
				{/if}
				{#if farewell.kept.length > 0}
					<div data-testid="kept-orgs">
						<h4>{i18n.t('deleteAccount.kept')}</h4>
						{@render places(farewell.kept)}
						<p>{i18n.t('deleteAccount.keptWhy')}</p>
					</div>
				{/if}
				<p>
					{i18n.t('deleteAccount.export')}
					<a href={resolve('/(app)/reports')}>{i18n.t('deleteAccount.toReports')}</a>
				</p>
				{#if hasPassword}
					<FormInput
						form={deleteForm}
						name="password"
						type="password"
						label={i18n.t('confirmPassword.label')}
						bind:value={$form.password}
						autocomplete="current-password"
					/>
				{/if}
			{/if}
		</div>
		<div class="app-dialog__footer flex justify-end gap-3">
			<Button type="button" variant="outline" onclick={() => (open = false)}>
				{i18n.t(blocked ? 'common.close' : 'common.cancel')}
			</Button>
			{#if farewell && !blocked}
				<Button type="submit" variant="destructive" disabled={$submitting}>
					{i18n.t('deleteAccount.go')}
				</Button>
			{/if}
		</div>
	</form>
</AppDialog>

<style>
	.body {
		display: flex;
		flex-direction: column;
		gap: var(--s-4);
		font-size: 14px;
	}
	.body p {
		margin: 0;
		color: var(--slate);
		font-size: inherit;
	}
	h4 {
		margin: 0;
		font-size: 14px;
		font-weight: 600;
	}
	ul {
		margin: 4px 0;
		padding-left: 20px;
		list-style: disc;
		overflow-wrap: anywhere;
	}
	a {
		color: var(--link);
	}
</style>
