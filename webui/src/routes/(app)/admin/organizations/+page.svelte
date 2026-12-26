<script lang="ts">
	import { resolve } from '$app/paths';
	import { errorText } from '#lib/api.js';
	import { createOrg, deleteOrg, updateOrg, type AdminOrg } from '#lib/calls/admin.js';
	import AppDialog from '#lib/components/AppDialog.svelte';
	import ConfirmDialog from '#lib/components/ConfirmDialog.svelte';
	import FormInput from '#lib/components/FormInput.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { createForm } from '#lib/form.js';
	import { i18n } from '#lib/i18n/index.js';
	import { refreshAll } from '#lib/refresh.svelte.js';
	import { AdminOrgSchema } from '#lib/schemas/platform.js';

	let { data } = $props();

	let showForm = $state(false);
	/** `null`: a new one. */
	let editOrg = $state<AdminOrg | null>(null);
	let deleteConfirm = $state<string | null>(null);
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

	const orgForm = createForm(AdminOrgSchema, { name: '', slug: '' }, async ({ name, slug }) => {
		await (editOrg ? updateOrg(editOrg.id, name, slug) : createOrg(name, slug));
		await refreshAll();
		showForm = false;
	});
	const { form, enhance, submitting } = orgForm;

	function openForm(org: AdminOrg | null) {
		editOrg = org;
		orgForm.reset({ data: { name: org?.name ?? '', slug: org?.slug ?? '' } });
		showForm = true;
	}
</script>

<div class="page">
	<div class="page__header">
		<div>
			<h1 class="page__title">{i18n.t('admin.orgs.title')}</h1>
			<p class="page__sub">{i18n.t('admin.orgs.subtitleCount', { n: data.orgs.length })}</p>
		</div>
		<div class="page__actions">
			<Button onclick={() => openForm(null)}>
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
				{i18n.t('admin.orgs.create')}
			</Button>
		</div>
	</div>

	{#if failure}
		<div class="alert alert--danger" style="margin-bottom:var(--s-4)">{failure}</div>
	{/if}

	<table class="table">
		<thead>
			<tr>
				<th>{i18n.t('admin.orgs.col.name')}</th>
				<th>{i18n.t('admin.orgs.col.slug')}</th>
				<th>{i18n.t('admin.orgs.col.kind')}</th>
				<th>{i18n.t('admin.orgs.col.members')}</th>
				<th style="text-align:right">{i18n.t('common.actions')}</th>
			</tr>
		</thead>
		<tbody>
			{#each data.orgs as org (org.id)}
				<tr>
					<td style="font-weight:600">{org.name}</td>
					<td><code style="font-size:12px;color:var(--slate)">{org.slug}</code></td>
					<td>
						<span class="badge {org.kind === 'personal' ? 'badge--grey' : 'badge--green'}">
							{org.kind === 'personal'
								? i18n.t('admin.orgs.kind.personal')
								: i18n.t('admin.orgs.kind.team')}
						</span>
					</td>
					<td>{org.memberCount}</td>
					<td style="text-align:right">
						<div style="display:flex;gap:8px;justify-content:flex-end">
							<a
								href={resolve('/(app)/admin/organizations/[id]', { id: org.id })}
								class="btn btn--ghost btn--sm"
							>
								{i18n.t('common.details')}
							</a>
							<Button variant="outline" size="sm" onclick={() => openForm(org)}>
								{i18n.t('common.edit')}
							</Button>
							<Button
								variant="outline"
								size="sm"
								class="text-[var(--danger)]"
								onclick={() => (deleteConfirm = org.id)}
							>
								{i18n.t('common.delete')}
							</Button>
						</div>
					</td>
				</tr>
			{/each}
		</tbody>
	</table>
</div>

<AppDialog
	bind:open={showForm}
	title={editOrg ? i18n.t('admin.orgs.edit') : i18n.t('admin.orgs.create')}
	wrapBody={false}
>
	<form class="app-dialog__form" method="POST" {@attach enhance}>
		<div class="app-dialog__body">
			<FormInput
				form={orgForm}
				name="name"
				label={i18n.t('admin.orgs.col.name')}
				bind:value={$form.name}
				placeholder="Nordlicht Demo GmbH"
			/>
			<FormInput
				form={orgForm}
				name="slug"
				label={i18n.t('admin.orgs.col.slug')}
				bind:value={$form.slug}
				placeholder="demo-gmbh"
			/>
		</div>
		<div class="app-dialog__footer flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
			<Button type="button" variant="outline" onclick={() => (showForm = false)}>
				{i18n.t('common.cancel')}
			</Button>
			<Button type="submit" disabled={$submitting}>
				{editOrg ? i18n.t('common.save') : i18n.t('common.create')}
			</Button>
		</div>
	</form>
</AppDialog>

<ConfirmDialog
	open={deleteConfirm !== null}
	title={i18n.t('admin.orgs.delete')}
	description={i18n.t('admin.orgs.deleteBody')}
	onConfirm={() => {
		const id = deleteConfirm;
		return id && change(() => deleteOrg(id));
	}}
	onCancel={() => (deleteConfirm = null)}
	onDone={() => (deleteConfirm = null)}
/>
