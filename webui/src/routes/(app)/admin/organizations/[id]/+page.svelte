<script lang="ts">
	import { resolve } from '$app/paths';
	import { untrack } from 'svelte';
	import { toast } from 'svelte-sonner';
	import { errorText } from '#lib/api.js';
	import {
		addOrgMember,
		removeOrgMember,
		setOrgMemberRole,
		setOrgSeats,
		setOrgUploads
	} from '#lib/calls/admin.js';
	import { liftRequirement } from '#lib/calls/providers.js';
	import AppDialog from '#lib/components/AppDialog.svelte';
	import ConfirmDialog from '#lib/components/ConfirmDialog.svelte';
	import FormInput from '#lib/components/FormInput.svelte';
	import OrgAddress from '#lib/components/OrgAddress.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Form from '#lib/components/ui/form/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import * as Select from '#lib/components/ui/select/index.js';
	import { i18n } from '#lib/i18n/index.js';
	import { formatBytes } from '#lib/files.js';
	import { createForm } from '#lib/form.js';
	import { refreshAll } from '#lib/refresh.svelte.js';
	import { EMPTY_ACCOUNT, OrgMemberSchema } from '#lib/schemas/members.js';
	import { OrgSeatsSchema } from '#lib/schemas/platform.js';
	import type { Role } from '#lib/types.js';

	let { data } = $props();

	// One page per organisation: the form starts with what is stored.
	const seatsForm = createForm(
		OrgSeatsSchema,
		{ seats: untrack(() => data.org.seats?.toString() ?? '') },
		async ({ seats }) => {
			await setOrgSeats(data.org.id, seats === '' ? null : Number(seats));
			await refreshAll();
		},
		{ failed: 'seats', done: () => toast.success(i18n.t('adminSettings.saved')) }
	);
	const { form: own, enhance: savesSeats, submitting: savingSeats } = seatsForm;

	let showAddMember = $state(false);
	let removeConfirm = $state<string | null>(null);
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

	const isPersonal = $derived(data.org.kind === 'personal');

	const roleItems = $derived([
		{ value: 'member', label: i18n.t('role.member') },
		{ value: 'orgadmin', label: i18n.t('role.orgadmin') }
	]);

	// Upload override (docu/feat/collaboration P2): null = platform default.
	const uploadsValue = $derived(
		data.org.uploadsEnabled === null ? 'default' : data.org.uploadsEnabled ? 'on' : 'off'
	);
	const uploadItems = $derived([
		{ value: 'default', label: i18n.t('admin.org.uploads.default') },
		{ value: 'on', label: i18n.t('admin.org.uploads.on') },
		{ value: 'off', label: i18n.t('admin.org.uploads.off') }
	]);
	const setUploads = (value: string) =>
		change(() => setOrgUploads(data.org.id, value === 'default' ? null : value === 'on'));

	const memberForm = createForm(OrgMemberSchema, EMPTY_ACCOUNT, async (account) => {
		await addOrgMember(data.org.id, account);
		await refreshAll();
		showAddMember = false;
	});
	const { form: member, enhance, submitting } = memberForm;
</script>

<div class="page">
	<div class="page__header">
		<div>
			<a
				href={resolve('/(app)/admin/organizations')}
				style="font-size:12px;color:var(--slate);text-decoration:none"
			>
				← {i18n.t('admin.orgs.title')}
			</a>
			<h1 class="page__title" style="margin-top:4px">{data.org.name}</h1>
			<p class="page__sub">
				{i18n.t('admin.orgs.col.slug')}: <code>{data.org.slug}</code> ·
				{data.org.kind === 'personal'
					? i18n.t('admin.orgs.kind.personal')
					: i18n.t('admin.orgs.kind.team')} ·
				{data.members.length}
				{i18n.t('admin.org.members')}
			</p>
			{#if !isPersonal}<OrgAddress slug={data.org.slug} />{/if}
		</div>
		{#if !isPersonal}
			<div class="page__actions">
				<Button
					variant="default"
					onclick={() => {
						memberForm.reset();
						showAddMember = true;
					}}
				>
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
					{i18n.t('admin.org.addMember')}
				</Button>
			</div>
		{/if}
	</div>

	{#if failure}
		<div class="alert alert--danger" style="margin-bottom:var(--s-4)">{failure}</div>
	{/if}

	{#if data.providerRequired}
		<section class="card" style="margin-bottom:var(--s-5)" data-testid="org-provider-required">
			<div class="card__hd">
				<div>
					<h3 class="card__title">{i18n.t('admin.org.providerTitle')}</h3>
					<p class="card__sub">{i18n.t('admin.org.providerHint')}</p>
				</div>
				<Button variant="outline" onclick={() => change(() => liftRequirement(data.org.id))}>
					{i18n.t('admin.org.providerLift')}
				</Button>
			</div>
		</section>
	{/if}

	<section class="card" style="margin-bottom:var(--s-5)" data-testid="org-uploads-override">
		<div class="card__hd">
			<div>
				<h3 class="card__title">{i18n.t('admin.org.uploadsTitle')}</h3>
				<p class="card__sub">
					{i18n.t('admin.org.uploadsUsage', {
						used: formatBytes(data.uploads.usedBytes),
						state: data.uploads.enabled
							? i18n.t('settings.uploadsOn')
							: i18n.t('settings.uploadsOff')
					})}
				</p>
			</div>
			<Select.Root type="single" bind:value={() => uploadsValue, setUploads} items={uploadItems}>
				<Select.Trigger class="w-[200px]" aria-label={i18n.t('admin.org.uploadsTitle')}>
					{uploadItems.find((i) => i.value === uploadsValue)?.label}
				</Select.Trigger>
				<Select.Content>
					{#each uploadItems as item (item.value)}
						<Select.Item value={item.value} label={item.label} />
					{/each}
				</Select.Content>
			</Select.Root>
		</div>
	</section>

	{#if !isPersonal}
		<section class="card" style="margin-bottom:var(--s-5)" data-testid="org-seats">
			<form class="card__hd" method="POST" {@attach savesSeats}>
				<div>
					<h3 class="card__title">{i18n.t('admin.org.seatsTitle')}</h3>
					<p class="card__sub">
						{data.seats.limit === null
							? i18n.t('admin.org.seatsOpen', { taken: data.seats.taken })
							: i18n.t('admin.org.seatsUsage', {
									taken: data.seats.taken,
									limit: data.seats.limit
								})}
						{i18n.t('admin.org.seatsHint')}
					</p>
				</div>
				<div style="display:flex;gap:8px;align-items:flex-start">
					<Form.Field form={seatsForm} name="seats" class="space-y-1">
						<Form.Control>
							{#snippet children({ props })}
								<Input
									{...props}
									bind:value={$own.seats}
									inputmode="numeric"
									class="w-[140px]"
									aria-label={i18n.t('admin.org.seatsTitle')}
									placeholder={i18n.t('admin.org.uploads.default')}
								/>
							{/snippet}
						</Form.Control>
						<Form.FieldErrors />
					</Form.Field>
					<Button type="submit" variant="outline" disabled={$savingSeats}>
						{i18n.t('common.save')}
					</Button>
				</div>
			</form>
		</section>
	{/if}

	<table class="table">
		<thead>
			<tr>
				<th>{i18n.t('admin.users.col.name')}</th>
				<th>{i18n.t('common.email')}</th>
				<th>{i18n.t('common.role')}</th>
				<th>{i18n.t('profile.jobTitle')}</th>
				<th style="text-align:right">{i18n.t('common.actions')}</th>
			</tr>
		</thead>
		<tbody>
			{#each data.members as member (member.id)}
				<tr>
					<td>
						<div style="display:flex;align-items:center;gap:8px">
							<div class="avatar-box" style="background:{member.color}">
								{member.initials}
							</div>
							<span style="font-weight:600">{member.firstName} {member.lastName}</span>
						</div>
					</td>
					<td style="color:var(--slate)">{member.email}</td>
					<td>
						<Select.Root
							type="single"
							items={roleItems}
							bind:value={
								() => member.role,
								(role) => change(() => setOrgMemberRole(data.org.id, member.id, role as Role))
							}
						>
							<Select.Trigger size="sm" class="w-[130px]">
								<Select.Value />
							</Select.Trigger>
							<Select.Content>
								{#each roleItems as role (role.value)}
									<Select.Item value={role.value} label={role.label} />
								{/each}
							</Select.Content>
						</Select.Root>
					</td>
					<td style="color:var(--slate);font-size:13px">{member.jobTitle}</td>
					<td style="text-align:right">
						<Button
							variant="ghost"
							size="sm"
							class="text-[var(--danger)]"
							onclick={() => (removeConfirm = member.id)}
						>
							{i18n.t('settings.users.remove')}
						</Button>
					</td>
				</tr>
			{/each}
		</tbody>
	</table>
</div>

<AppDialog bind:open={showAddMember} title={i18n.t('admin.org.addMember')} wrapBody={false}>
	<form class="app-dialog__form" method="POST" {@attach enhance}>
		<div class="app-dialog__body">
			<p style="font-size:13px;color:var(--slate);margin:0 0 var(--s-4)">
				{i18n.t('admin.org.addMemberHint')}
			</p>
			<FormInput
				form={memberForm}
				name="email"
				type="email"
				label="{i18n.t('common.email')} *"
				bind:value={$member.email}
				placeholder="anna@firma.de"
			/>
			<div style="display:grid;grid-template-columns:1fr 1fr;gap:var(--s-4)">
				<FormInput
					form={memberForm}
					name="firstName"
					label={i18n.t('auth.firstName')}
					bind:value={$member.firstName}
					placeholder="Anna"
				/>
				<FormInput
					form={memberForm}
					name="lastName"
					label={i18n.t('auth.lastName')}
					bind:value={$member.lastName}
					placeholder="Berger"
				/>
			</div>
			<FormInput
				form={memberForm}
				name="username"
				label={i18n.t('common.username')}
				bind:value={$member.username}
				placeholder="anna"
			/>
			<FormInput
				form={memberForm}
				name="jobTitle"
				label={i18n.t('profile.jobTitle')}
				bind:value={$member.jobTitle}
				placeholder="Software Engineer"
			/>
			<FormInput
				form={memberForm}
				name="password"
				type="password"
				label={i18n.t('auth.password')}
				bind:value={$member.password}
				placeholder={i18n.t('auth.passwordMinPlaceholder')}
				autocomplete="new-password"
			/>
			<Form.Field form={memberForm} name="role" class="field space-y-0">
				<Select.Root type="single" bind:value={$member.role} items={roleItems}>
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
		<div class="app-dialog__footer flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
			<Button type="button" variant="outline" onclick={() => (showAddMember = false)}>
				{i18n.t('common.cancel')}
			</Button>
			<Button type="submit" disabled={$submitting}>{i18n.t('common.add')}</Button>
		</div>
	</form>
</AppDialog>

<ConfirmDialog
	open={removeConfirm !== null}
	title={i18n.t('admin.org.removeMember')}
	description={i18n.t('admin.org.removeBody')}
	confirmLabel={i18n.t('settings.users.remove')}
	onConfirm={() => {
		const id = removeConfirm;
		return id && change(() => removeOrgMember(data.org.id, id));
	}}
	onCancel={() => (removeConfirm = null)}
	onDone={() => (removeConfirm = null)}
/>
