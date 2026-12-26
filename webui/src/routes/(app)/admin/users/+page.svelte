<script lang="ts">
	import { errorText } from '#lib/api.js';
	import { createUser, deleteUser, lockUser, setSuperadmin, unlockUser } from '#lib/calls/admin.js';
	import AppDialog from '#lib/components/AppDialog.svelte';
	import ConfirmDialog from '#lib/components/ConfirmDialog.svelte';
	import FormInput from '#lib/components/FormInput.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Form from '#lib/components/ui/form/index.js';
	import * as Select from '#lib/components/ui/select/index.js';
	import { createForm } from '#lib/form.js';
	import { i18n } from '#lib/i18n/index.js';
	import { refreshAll } from '#lib/refresh.svelte.js';
	import { EMPTY_ACCOUNT, PlatformAccountSchema } from '#lib/schemas/members.js';
	import type { Role } from '#lib/types.js';

	let { data } = $props();

	let showCreate = $state(false);
	let deleteConfirm = $state<string | null>(null);
	let lockOpen = $state(false);
	/** Kept while the dialog closes, so its text does not change. */
	let lockId = $state('');
	const lockTarget = $derived(data.users.find((u) => u.id === lockId));
	let filterOrg = $state('');

	/** Why the last change of a row was refused. */
	let failure = $state('');

	/** Makes a change and loads the page again. */
	async function change(run: () => Promise<void>) {
		failure = '';
		try {
			await run();
			await refreshAll();
		} catch (err) {
			failure = errorText(err);
		}
	}

	const orgFilterItems = $derived([
		{ value: '', label: i18n.t('admin.users.allOrgs') },
		...data.orgs.map((org) => ({ value: org.id, label: org.name }))
	]);

	const orgItems = $derived([
		{ value: '', label: i18n.t('admin.users.noOrg') },
		...data.orgs
			.filter((org) => org.kind !== 'personal')
			.map((org) => ({ value: org.id, label: org.name }))
	]);

	const roleItems = $derived([
		{ value: 'member', label: i18n.t('role.member') },
		{ value: 'orgadmin', label: i18n.t('role.orgadmin') }
	]);

	const accountForm = createForm(
		PlatformAccountSchema,
		{ ...EMPTY_ACCOUNT, orgId: '', isSuperadmin: false },
		async (account) => {
			await createUser(account);
			await refreshAll();
			showCreate = false;
		}
	);
	const { form: account, enhance, submitting } = accountForm;

	function openCreate() {
		accountForm.reset();
		showCreate = true;
	}

	const filtered = $derived(
		filterOrg
			? data.users.filter((u) => u.memberships.some((m) => m.orgId === filterOrg))
			: data.users
	);

	function org(orgId: string) {
		return data.orgs.find((o) => o.id === orgId);
	}

	const roleLabel = (role: Role | 'superadmin') => i18n.t(`role.${role}`);
</script>

<div class="page">
	<div class="page__header">
		<div>
			<h1 class="page__title">{i18n.t('admin.users.title')}</h1>
			<p class="page__sub">{data.users.length} {i18n.t('admin.kpi.users')}</p>
		</div>
		<div class="page__actions">
			<Select.Root type="single" bind:value={filterOrg} items={orgFilterItems}>
				<Select.Trigger size="sm" class="w-[180px]">
					<Select.Value placeholder={i18n.t('admin.users.filterOrg')} />
				</Select.Trigger>
				<Select.Content>
					<Select.Item value="" label={i18n.t('admin.users.allOrgs')} />
					{#each data.orgs as org (org.id)}
						<Select.Item value={org.id} label={org.name} />
					{/each}
				</Select.Content>
			</Select.Root>
			<Button variant="default" onclick={openCreate}>
				<svg
					width="14"
					height="14"
					viewBox="0 0 24 24"
					fill="none"
					stroke="currentColor"
					stroke-width="2.5"
				>
					<line x1="12" y1="5" x2="12" y2="19" /><line x1="5" y1="12" x2="19" y2="12" />
				</svg>
				{i18n.t('admin.users.create')}
			</Button>
		</div>
	</div>

	{#if failure}
		<div class="alert alert--danger" style="margin-bottom:var(--s-4)">{failure}</div>
	{/if}

	<table class="table">
		<thead>
			<tr>
				<th>{i18n.t('admin.users.col.name')}</th>
				<th>{i18n.t('admin.users.col.email')}</th>
				<th>{i18n.t('admin.users.col.orgsRoles')}</th>
				<th style="text-align:right">{i18n.t('common.actions')}</th>
			</tr>
		</thead>
		<tbody>
			{#each filtered as user (user.id)}
				<tr>
					<td>
						<div style="display:flex;align-items:center;gap:8px">
							<div class="avatar-box" style="background:{user.color}">
								{user.initials}
							</div>
							<div>
								<div style="font-weight:600">
									{user.firstName}
									{user.lastName}
									{#if user.disabledAt}
										<span class="badge badge--red" data-testid="locked-{user.email}">
											{i18n.t('admin.users.locked')}
										</span>
									{/if}
								</div>
								<div style="font-size:11px;color:var(--slate)">@{user.username}</div>
							</div>
						</div>
					</td>
					<td style="color:var(--slate)">{user.email}</td>
					<td>
						<div class="chips" data-testid="roles-{user.email}">
							{#each user.memberships as m (m.orgId)}
								{const o = $derived(org(m.orgId))}
								<span class={['chip', { 'chip--active': m.orgId === user.orgId }]}>
									<span class="chip__org">
										{o?.kind === 'personal'
											? i18n.t('userMenu.personalWorkspace')
											: (o?.name ?? m.orgId)}
									</span>
									<span
										class="badge {m.role === 'orgadmin'
											? 'badge--green'
											: m.role === 'solo'
												? 'badge--wine'
												: 'badge--grey'}"
									>
										{roleLabel(m.role)}
									</span>
								</span>
							{:else}
								<span style="color:var(--mute)">—</span>
							{/each}
							{#if user.isSuperadmin}
								<span class="badge badge--wine">{roleLabel('superadmin')}</span>
							{/if}
						</div>
					</td>
					<td style="text-align:right;white-space:nowrap">
						{#if user.memberships.every((m) => m.role !== 'solo')}
							<Button
								variant="outline"
								size="sm"
								onclick={() => change(() => setSuperadmin(user.id, !user.isSuperadmin))}
							>
								{user.isSuperadmin
									? i18n.t('admin.users.revokeSuperadmin')
									: i18n.t('admin.users.grantSuperadmin')}
							</Button>
						{/if}
						{#if user.disabledAt}
							<Button variant="outline" size="sm" onclick={() => change(() => unlockUser(user.id))}>
								{i18n.t('admin.users.unlock')}
							</Button>
						{:else if user.id !== data.currentUser?.id}
							<Button
								variant="outline"
								size="sm"
								onclick={() => {
									lockId = user.id;
									lockOpen = true;
								}}
							>
								{i18n.t('admin.users.lock')}
							</Button>
						{/if}
						<Button
							variant="outline"
							size="sm"
							class="text-[var(--danger)]"
							onclick={() => (deleteConfirm = user.id)}
						>
							{i18n.t('common.delete')}
						</Button>
					</td>
				</tr>
			{/each}
		</tbody>
	</table>
</div>

<AppDialog bind:open={showCreate} title={i18n.t('admin.users.create')} wrapBody={false}>
	<form class="app-dialog__form" method="POST" {@attach enhance}>
		<div class="app-dialog__body">
			<div style="display:grid;grid-template-columns:1fr 1fr;gap:var(--s-4)">
				<FormInput
					form={accountForm}
					name="firstName"
					label="{i18n.t('auth.firstName')} *"
					bind:value={$account.firstName}
					placeholder="Anna"
				/>
				<FormInput
					form={accountForm}
					name="lastName"
					label="{i18n.t('auth.lastName')} *"
					bind:value={$account.lastName}
					placeholder="Berger"
				/>
			</div>
			<FormInput
				form={accountForm}
				name="email"
				type="email"
				label="{i18n.t('common.email')} *"
				bind:value={$account.email}
				placeholder="anna@firma.de"
			/>
			<FormInput
				form={accountForm}
				name="username"
				label="{i18n.t('common.username')} *"
				bind:value={$account.username}
				placeholder="anna"
			/>
			<FormInput
				form={accountForm}
				name="jobTitle"
				label={i18n.t('profile.jobTitle')}
				bind:value={$account.jobTitle}
				placeholder="Software Engineer"
			/>
			<FormInput
				form={accountForm}
				name="password"
				type="password"
				label="{i18n.t('auth.password')} *"
				bind:value={$account.password}
				autocomplete="new-password"
			/>
			<div style="display:grid;grid-template-columns:1fr 1fr;gap:var(--s-4)">
				<Form.Field form={accountForm} name="orgId" class="field space-y-0">
					<Select.Root type="single" bind:value={$account.orgId} items={orgItems}>
						<Form.Control>
							{#snippet children({ props })}
								<Form.Label>{i18n.t('common.organization')}</Form.Label>
								<Select.Trigger {...props} class="w-full">
									<Select.Value placeholder={i18n.t('admin.users.noOrg')} />
								</Select.Trigger>
							{/snippet}
						</Form.Control>
						<Select.Content>
							{#each orgItems as item (item.value)}
								<Select.Item value={item.value} label={item.label} />
							{/each}
						</Select.Content>
					</Select.Root>
					<Form.FieldErrors />
				</Form.Field>
				<Form.Field form={accountForm} name="role" class="field space-y-0">
					<Select.Root type="single" bind:value={$account.role} items={roleItems}>
						<Form.Control>
							{#snippet children({ props })}
								<Form.Label>{i18n.t('common.role')}</Form.Label>
								<Select.Trigger {...props} class="w-full">
									<Select.Value placeholder={i18n.t('admin.pickRole')} />
								</Select.Trigger>
							{/snippet}
						</Form.Control>
						<Select.Content>
							{#each roleItems as item (item.value)}
								<Select.Item value={item.value} label={item.label} />
							{/each}
						</Select.Content>
					</Select.Root>
					<Form.FieldErrors />
				</Form.Field>
			</div>
			<label class="field" style="display:flex;align-items:center;gap:8px;flex-direction:row">
				<Checkbox bind:checked={$account.isSuperadmin} />
				<span>{i18n.t('admin.users.platformAdmin')}</span>
			</label>
			<p style="font-size:12px;color:var(--slate);margin:0">{i18n.t('admin.users.platformHint')}</p>
		</div>
		<div class="app-dialog__footer flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
			<Button type="button" variant="outline" onclick={() => (showCreate = false)}>
				{i18n.t('common.cancel')}
			</Button>
			<Button type="submit" disabled={$submitting}>{i18n.t('common.create')}</Button>
		</div>
	</form>
</AppDialog>

<ConfirmDialog
	open={deleteConfirm !== null}
	title={i18n.t('admin.users.delete')}
	description={i18n.t('admin.users.deleteBody')}
	onConfirm={() => {
		const id = deleteConfirm;
		return id && change(() => deleteUser(id));
	}}
	onCancel={() => (deleteConfirm = null)}
	onDone={() => (deleteConfirm = null)}
/>

<ConfirmDialog
	bind:open={lockOpen}
	title={i18n.t('admin.users.lockTitle', {
		name: `${lockTarget?.firstName ?? ''} ${lockTarget?.lastName ?? ''}`
	})}
	description={i18n.t('admin.users.lockBody') +
		(lockTarget?.recording ? ' ' + i18n.t('admin.users.lockRecording') : '')}
	confirmLabel={i18n.t('admin.users.lock')}
	onConfirm={() => change(() => lockUser(lockId))}
/>

<style>
	.chips {
		display: flex;
		gap: 6px;
		flex-wrap: wrap;
	}
	.chip {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		padding: 2px 4px 2px 8px;
		border: 1px solid var(--line);
		border-radius: 999px;
		font-size: 12px;
	}
	.chip--active {
		border-color: var(--wine);
	}
	.chip__org {
		color: var(--ink);
		font-weight: 600;
	}
</style>
