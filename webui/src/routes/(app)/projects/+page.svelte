<script lang="ts">
	import { resolve } from '$app/paths';
	import { errorText } from '#lib/api.js';
	import { createProject, deleteProject, updateProject } from '#lib/calls/master-data.js';
	import { createForm } from '#lib/form.js';
	import { refreshAll } from '#lib/refresh.svelte.js';
	import { ProjectFormSchema } from '#lib/schemas/project.js';
	import AppDialog from '#lib/components/AppDialog.svelte';
	import AgentMarker from '#lib/components/agent/AgentMarker.svelte';
	import MasterDataHistory from '#lib/components/agent/MasterDataHistory.svelte';
	import { can } from '#lib/store/user.js';
	import ConfirmDialog from '#lib/components/ConfirmDialog.svelte';
	import ProjektAktionenItems from '#lib/components/ProjektAktionenItems.svelte';
	import type { Project } from '#lib/types.js';
	import { i18n } from '#lib/i18n/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as ContextMenu from '#lib/components/ui/context-menu/index.js';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import * as Form from '#lib/components/ui/form/index.js';
	import * as Select from '#lib/components/ui/select/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';

	let { data } = $props();

	const draftOf = (project: Project | null) => ({
		title: project?.title ?? '',
		customerId: project?.customerId ?? '',
		status: project?.status ?? ('active' as const),
		budgetHours: project?.budgetHours ?? 0,
		billable: project?.billable ?? true,
		lead: project?.lead ?? '',
		description: project?.description ?? ''
	});

	let showModal = $state(false);
	let editProject = $state.raw<Project | null>(null);

	const projectFormApi = createForm(
		ProjectFormSchema,
		draftOf(null),
		async (project) => {
			if (editProject) await updateProject(editProject.id, project);
			else await createProject(project);
			await refreshAll();
		},
		{ failed: 'title', done: () => (showModal = false) }
	);
	const { form: projectData, enhance: projectEnhance } = projectFormApi;

	/** Customer and person names for the history's snapshots. */
	const historyNames = $derived(
		Object.fromEntries([
			...data.customers.map((c) => [c.id, c.name]),
			...data.users.map((u) => [u.id, `${u.firstName} ${u.lastName}`.trim()])
		])
	);
	let deleteConfirm = $state<string | null>(null);
	let deleteError = $state('');

	async function remove() {
		if (!deleteConfirm) return;
		deleteError = '';
		try {
			await deleteProject(deleteConfirm);
			await refreshAll();
		} catch (err) {
			deleteError = errorText(err);
		}
	}

	const STATUS_OPTIONS = $derived.by(() => {
		void i18n.locale;
		return [
			['active', i18n.t('projects.status.active')],
			['paused', i18n.t('projects.status.paused')],
			['internal', i18n.t('projects.status.internal')],
			['done', i18n.t('projects.status.done')]
		] as const;
	});

	const customerItems = $derived.by(() => {
		void i18n.locale;
		return [
			{ value: '', label: i18n.t('projects.internalOption') },
			...data.customers.map((c) => ({ value: c.id, label: c.name }))
		];
	});

	const statusItems = $derived(STATUS_OPTIONS.map(([value, label]) => ({ value, label })));

	const billableItems = $derived.by(() => {
		void i18n.locale;
		return [
			{ value: 'true', label: i18n.t('common.yes') },
			{ value: 'false', label: i18n.t('common.no') }
		];
	});

	const leadItems = $derived.by(() => {
		void i18n.locale;
		return [
			{ value: '', label: i18n.t('projects.leadNone') },
			...data.users.map((u) => ({
				value: u.id,
				label: `${u.firstName} ${u.lastName}`
			}))
		];
	});

	/** `null`: a new one. */
	function openDialog(project: Project | null) {
		editProject = project;
		projectFormApi.reset({ data: draftOf(project) });
		showModal = true;
	}

	const projects = $derived(data.projects);

	let activeFilter = $state('alle');

	const filters = $derived.by(() => {
		void i18n.locale;
		return [
			{ id: 'alle', label: i18n.t('common.filterAll') },
			{ id: 'active', label: i18n.t('projects.status.active') },
			{ id: 'paused', label: i18n.t('projects.status.paused') },
			{ id: 'internal', label: i18n.t('projects.status.internal') }
		];
	});

	const filteredProjects = $derived(
		projects.filter((p) => {
			if (activeFilter === 'alle') return true;
			return p.status === activeFilter;
		})
	);

	type ProjectGroup = {
		key: string;
		label: string;
		color: string;
		initials: string;
		projects: Project[];
	};

	const projectGroups = $derived.by((): ProjectGroup[] => {
		void i18n.locale;
		const map = new Map<string, Project[]>();
		for (const p of filteredProjects) {
			const key = p.customerId ?? '__internal__';
			const list = map.get(key) ?? [];
			list.push(p);
			map.set(key, list);
		}

		return [...map.entries()]
			.map(([key, projs]) => {
				const cust = key === '__internal__' ? null : getCustomer(key);
				return {
					key,
					label: cust?.name ?? data.organization?.name ?? i18n.t('common.internal'),
					color: cust?.color ?? '#2B6CB0',
					initials: cust?.initials ?? 'AD',
					projects: [...projs].sort((a, b) => i18n.compare(a.title, b.title))
				};
			})
			.sort((a, b) => {
				if (a.key === '__internal__') return 1;
				if (b.key === '__internal__') return -1;
				return i18n.compare(a.label, b.label);
			});
	});

	function filterCount(id: string) {
		if (id === 'alle') return projects.length;
		return projects.filter((p) => p.status === id).length;
	}

	function getCustomer(id: string | null) {
		return id ? data.customers.find((c) => c.id === id) : null;
	}

	function getLead(id: string | null) {
		return id ? data.users.find((u) => u.id === id) : null;
	}

	function statusBadgeClass(status: string) {
		if (status === 'active') return 'badge--green';
		if (status === 'paused') return 'badge--grey';
		if (status === 'internal') return 'badge--teal';
		if (status === 'done') return 'badge--grey';
		return 'badge--grey';
	}

	function statusLabel(status: string) {
		if (status === 'active') return i18n.t('projects.status.active');
		if (status === 'paused') return i18n.t('projects.status.paused');
		if (status === 'internal') return i18n.t('projects.status.internal');
		if (status === 'done') return i18n.t('projects.status.done');
		return status;
	}
</script>

<div class="page">
	<div class="page__header">
		<div>
			<h1 class="page__title">
				{i18n.t('projects.title')}
			</h1>
			<p class="page__sub">
				{i18n.t('projects.subtitleStats', {
					n: projects.length,
					active: projects.filter((p) => p.status === 'active').length
				})}
			</p>
		</div>
		<div class="page__actions">
			<div class="seg-filter" role="tablist" aria-label={i18n.t('projects.filterAria')}>
				{#each filters as f (f.id)}
					<button
						type="button"
						role="tab"
						aria-selected={activeFilter === f.id}
						class="seg-filter__btn {activeFilter === f.id ? 'seg-filter__btn--active' : ''}"
						onclick={() => (activeFilter = f.id)}
					>
						{f.label}<span class="seg-filter__count">{filterCount(f.id)}</span>
					</button>
				{/each}
			</div>
			<Button variant="default" onclick={() => openDialog(null)}>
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
				{i18n.t('projects.new')}
			</Button>
		</div>
	</div>

	{#if deleteError}
		<div class="alert alert--danger" style="margin-bottom:var(--s-4)">{deleteError}</div>
	{/if}

	{#if filteredProjects.length === 0}
		<p class="page__sub" style="padding:var(--s-8) 0;text-align:center">
			{i18n.t('projects.empty')}
		</p>
	{:else}
		<div class="scroll-x">
			<div class="projTable" style="min-width:720px">
				<div class="projTable__hd projTable__cols">
					<span>{i18n.t('projects.col.project')}</span>
					<span>{i18n.t('projects.status')}</span>
					<span>{i18n.t('projects.lead')}</span>
					<span style="text-align:center">{i18n.t('reports.col.bookings')}</span>
					<span class="col-budget">{i18n.t('projects.budget')}</span>
					<span class="col-actions" aria-hidden="true"></span>
				</div>

				{#each projectGroups as group (group.key)}
					<section class="projGroup" style="--group-color: {group.color}">
						<header class="projGroup__hd">
							<div class="avatar-box sm" style="background:{group.color}">{group.initials}</div>
							<span class="projGroup__name">{group.label}</span>
							<span class="projGroup__count">
								{group.projects.length}
								{group.projects.length === 1
									? i18n.t('projects.col.project')
									: i18n.t('projects.col.projects')}
							</span>
						</header>

						{#each group.projects as proj (proj.id)}
							{const lead = $derived(getLead(proj.lead))}
							{const entryCount = $derived(data.bookings[proj.id] ?? 0)}
							{const spentH = $derived((data.spentByProject[proj.id] ?? 0) / 3600)}
							{const pct = $derived(
								proj.budgetHours > 0 ? Math.min((spentH / proj.budgetHours) * 100, 100) : 0
							)}
							{const isOver = $derived(proj.budgetHours > 0 && spentH > proj.budgetHours)}
							{const isWarn = $derived(pct >= 80 && !isOver)}
							<ContextMenu.Root>
								<ContextMenu.Trigger class="projTable__row">
									<div>
										<a
											href={resolve('/(app)/projects/[id]', { id: proj.id })}
											class="projTable__title"
										>
											{proj.title}
										</a>
										<AgentMarker via={proj.agentVia} compact />
									</div>

									<div>
										<span class="badge {statusBadgeClass(proj.status)} badge--dot">
											{statusLabel(proj.status)}
										</span>
									</div>

									<div style="font-size:13px;color:var(--slate)">
										{#if lead}{lead.firstName}{:else}—{/if}
									</div>

									<div class="projTable__col-num">{entryCount}</div>

									<div class="projTable__budget">
										{#if proj.budgetHours > 0}
											<span class="projTable__budget-h {isOver ? 'over' : isWarn ? 'warn' : ''}">
												{spentH.toFixed(0)} / {i18n.formatNumber(proj.budgetHours)} h
											</span>
											<div class="prog">
												<div
													class="prog__fill {isOver ? 'over' : isWarn ? 'warn' : 'ok'}"
													style="width:{pct}%"
												></div>
											</div>
										{:else}
											<span class="projTable__budget-empty">—</span>
										{/if}
									</div>

									<div
										class="projTable__actions"
										role="presentation"
										onclick={(e) => e.stopPropagation()}
									>
										<DropdownMenu.Root>
											<DropdownMenu.Trigger>
												{#snippet child({ props })}
													<Button
														{...props}
														variant="ghost"
														size="icon-sm"
														aria-label={i18n.t('common.actions')}
													>
														<svg
															width="14"
															height="14"
															viewBox="0 0 24 24"
															fill="currentColor"
															aria-hidden="true"
														>
															<circle cx="5" cy="12" r="1.75" /><circle
																cx="12"
																cy="12"
																r="1.75"
															/><circle cx="19" cy="12" r="1.75" />
														</svg>
													</Button>
												{/snippet}
											</DropdownMenu.Trigger>
											<DropdownMenu.Content align="end" class="w-44">
												<ProjektAktionenItems
													{proj}
													variant="dropdown"
													onEdit={() => openDialog(proj)}
													onDelete={() => (deleteConfirm = proj.id)}
												/>
											</DropdownMenu.Content>
										</DropdownMenu.Root>
									</div>
								</ContextMenu.Trigger>

								<ContextMenu.Content class="w-44">
									<ProjektAktionenItems
										{proj}
										variant="context"
										onEdit={() => openDialog(proj)}
										onDelete={() => (deleteConfirm = proj.id)}
									/>
								</ContextMenu.Content>
							</ContextMenu.Root>
						{/each}
					</section>
				{/each}
			</div>
		</div>
	{/if}
</div>

<AppDialog
	bind:open={showModal}
	title={editProject ? i18n.t('projects.edit') : i18n.t('projects.new')}
	maxWidth="sm:max-w-xl"
	wrapBody={false}
>
	<form class="app-dialog__form" method="POST" {@attach projectEnhance}>
		<div class="app-dialog__body" style="display:flex;flex-direction:column;gap:var(--s-4)">
			<Form.Field form={projectFormApi} name="title">
				<Form.Control>
					{#snippet children({ props })}
						<Form.Label>{i18n.t('projects.titleLabel')} *</Form.Label>
						<Input
							{...props}
							bind:value={$projectData.title}
							placeholder={i18n.t('projects.titlePlaceholder')}
						/>
					{/snippet}
				</Form.Control>
				<Form.FieldErrors />
			</Form.Field>
			<Form.Field form={projectFormApi} name="customerId">
				<Select.Root type="single" bind:value={$projectData.customerId} items={customerItems}>
					<Form.Control>
						{#snippet children({ props })}
							<Form.Label>{i18n.t('projects.customer')}</Form.Label>
							<Select.Trigger {...props} class="w-full">
								<Select.Value placeholder={i18n.t('projects.internalOption')} />
							</Select.Trigger>
						{/snippet}
					</Form.Control>
					<Select.Content>
						<Select.Item value="" label={i18n.t('projects.internalOption')} />
						{#each data.customers as c (c.id)}
							<Select.Item value={c.id} label={c.name} />
						{/each}
					</Select.Content>
				</Select.Root>
				<Form.FieldErrors />
			</Form.Field>
			<div style="display:grid;grid-template-columns:1fr 1fr 1fr;gap:var(--s-3)">
				<Form.Field form={projectFormApi} name="status">
					<Select.Root type="single" bind:value={$projectData.status} items={statusItems}>
						<Form.Control>
							{#snippet children({ props })}
								<Form.Label>{i18n.t('projects.status')}</Form.Label>
								<Select.Trigger {...props} class="w-full">
									<Select.Value placeholder={i18n.t('projects.pickStatus')} />
								</Select.Trigger>
							{/snippet}
						</Form.Control>
						<Select.Content>
							{#each STATUS_OPTIONS as [val, lbl] (val)}
								<Select.Item value={val} label={lbl} />
							{/each}
						</Select.Content>
					</Select.Root>
					<Form.FieldErrors />
				</Form.Field>
				<Form.Field form={projectFormApi} name="budgetHours">
					<Form.Control>
						{#snippet children({ props })}
							<Form.Label>{i18n.t('projects.budgetHours')}</Form.Label>
							<Input
								{...props}
								type="number"
								min="0"
								step="0.5"
								bind:value={$projectData.budgetHours}
							/>
						{/snippet}
					</Form.Control>
					<Form.FieldErrors />
				</Form.Field>
				<Form.Field form={projectFormApi} name="billable">
					<Select.Root
						type="single"
						value={String($projectData.billable)}
						onValueChange={(v) => ($projectData.billable = v === 'true')}
						items={billableItems}
					>
						<Form.Control>
							{#snippet children({ props })}
								<Form.Label>{i18n.t('projects.billable')}</Form.Label>
								<Select.Trigger {...props} class="w-full">
									<Select.Value placeholder={i18n.t('projects.billable')} />
								</Select.Trigger>
							{/snippet}
						</Form.Control>
						<Select.Content>
							<Select.Item value="true" label={i18n.t('common.yes')} />
							<Select.Item value="false" label={i18n.t('common.no')} />
						</Select.Content>
					</Select.Root>
					<Form.FieldErrors />
				</Form.Field>
			</div>
			<Form.Field form={projectFormApi} name="lead">
				<Select.Root type="single" bind:value={$projectData.lead} items={leadItems}>
					<Form.Control>
						{#snippet children({ props })}
							<Form.Label>{i18n.t('projects.lead')}</Form.Label>
							<Select.Trigger {...props} class="w-full">
								<Select.Value placeholder={i18n.t('projects.leadNone')} />
							</Select.Trigger>
						{/snippet}
					</Form.Control>
					<Select.Content>
						<Select.Item value="" label={i18n.t('projects.leadNone')} />
						{#each data.users as u (u.id)}
							<Select.Item value={u.id} label="{u.firstName} {u.lastName}" />
						{/each}
					</Select.Content>
				</Select.Root>
				<Form.FieldErrors />
			</Form.Field>
			<Form.Field form={projectFormApi} name="description">
				<Form.Control>
					{#snippet children({ props })}
						<Form.Label>{i18n.t('projects.description')}</Form.Label>
						<Textarea {...props} rows={2} bind:value={$projectData.description}></Textarea>
					{/snippet}
				</Form.Control>
				<Form.FieldErrors />
			</Form.Field>
			{#if editProject}
				<MasterDataHistory
					canRevert={$can('projects:manage')}
					entity="project"
					id={editProject.id}
					names={historyNames}
					onRestored={() => (showModal = false)}
				/>
			{/if}
		</div>
		<div class="app-dialog__footer flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
			<Button type="button" variant="outline" onclick={() => (showModal = false)}>
				{i18n.t('common.cancel')}
			</Button>
			<Button type="submit" variant="default">
				{editProject ? i18n.t('common.save') : i18n.t('common.create')}
			</Button>
		</div>
	</form>
</AppDialog>

<ConfirmDialog
	open={deleteConfirm !== null}
	title={i18n.t('projects.delete')}
	description={i18n.t('projects.deleteBody')}
	onConfirm={remove}
	onCancel={() => (deleteConfirm = null)}
	onDone={() => (deleteConfirm = null)}
/>
