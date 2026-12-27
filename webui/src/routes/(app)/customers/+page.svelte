<script lang="ts">
	import { resolve } from '$app/paths';
	import { toast } from 'svelte-sonner';
	import { errorText } from '#lib/api.js';
	import { createCustomer, deleteCustomer, updateCustomer } from '#lib/calls/master-data.js';
	import { createForm } from '#lib/form.js';
	import { refreshAll } from '#lib/refresh.svelte.js';
	import { CustomerFormSchema } from '#lib/schemas/customer.js';
	import AppDialog from '#lib/components/AppDialog.svelte';
	import AgentMarker from '#lib/components/agent/AgentMarker.svelte';
	import MasterDataHistory from '#lib/components/agent/MasterDataHistory.svelte';
	import { can } from '#lib/store/user.js';
	import ConfirmDialog from '#lib/components/ConfirmDialog.svelte';
	import type { Customer } from '#lib/types.js';
	import { i18n } from '#lib/i18n/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import * as Form from '#lib/components/ui/form/index.js';

	let { data } = $props();

	const draftOf = (customer: Customer | null) => ({
		name: customer?.name ?? '',
		shortName: customer?.shortName ?? '',
		city: customer?.city ?? '',
		color: customer?.color ?? '#3D5A73'
	});

	let showModal = $state(false);
	let editCustomer = $state.raw<Customer | null>(null);
	let deleteConfirm = $state<string | null>(null);

	const customerFormApi = createForm(
		CustomerFormSchema,
		draftOf(null),
		async (customer) => {
			if (editCustomer) await updateCustomer(editCustomer.id, customer);
			else await createCustomer(customer);
			await refreshAll();
		},
		{ failed: 'name', done: () => (showModal = false) }
	);
	const { form: customerData, enhance: customerEnhance } = customerFormApi;

	/** `null`: a new one. */
	function openDialog(customer: Customer | null) {
		editCustomer = customer;
		customerFormApi.reset({ data: draftOf(customer) });
		showModal = true;
	}

	async function remove() {
		if (!deleteConfirm) return;
		try {
			await deleteCustomer(deleteConfirm);
			await refreshAll();
		} catch (err) {
			toast.error(errorText(err));
		}
	}

	function projectsForCustomer(customerId: string) {
		return data.projects.filter((p) => p.customerId === customerId);
	}

	function spentSecForCustomer(customerId: string) {
		const pids = projectsForCustomer(customerId).map((p) => p.id);
		return pids.reduce((s, pid) => s + (data.spentByProject[pid] ?? 0), 0);
	}

	function budgetHForCustomer(customerId: string) {
		return projectsForCustomer(customerId).reduce((s, p) => s + p.budgetHours, 0);
	}

	function statusLabel(status: string) {
		void i18n.locale;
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
				{i18n.t('customers.title')}
			</h1>
			<p class="page__sub">
				{i18n.t('customers.subtitleStats', {
					n: data.customers.length,
					h: Math.round(data.projects.reduce((s, p) => s + p.budgetHours, 0))
				})}
			</p>
		</div>
		<div class="page__actions">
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
				{i18n.t('customers.new')}
			</Button>
		</div>
	</div>

	<div class="grid-3 grid">
		{#each data.customers as customer (customer.id)}
			{const projs = $derived(projectsForCustomer(customer.id))}
			{const spentSec = $derived(spentSecForCustomer(customer.id))}
			{const budgetH = $derived(budgetHForCustomer(customer.id))}
			{const spentH = $derived(spentSec / 3600)}
			{const pct = $derived(budgetH > 0 ? Math.min((spentH / budgetH) * 100, 100) : 0)}
			<div class="card" style="padding:0;overflow:hidden">
				<div style="height:4px;background:{customer.color};width:100%"></div>
				<div style="padding:var(--s-5)">
					<div class="row gap-3" style="margin-bottom:var(--s-4);align-items:flex-start">
						<div class="avatar-box lg" style="background:{customer.color}">{customer.initials}</div>
						<div style="flex:1;min-width:0">
							<div style="font-weight:700;font-size:16px;line-height:1.2">
								{customer.name}
								<AgentMarker via={customer.agentVia} compact />
							</div>
							<div
								style="color:var(--slate);font-size:12px;margin-top:4px;display:flex;align-items:center;gap:4px"
							>
								<svg
									width="11"
									height="11"
									viewBox="0 0 24 24"
									fill="none"
									stroke="currentColor"
									stroke-width="2"
								>
									<path d="M21 10c0 7-9 13-9 13s-9-6-9-13a9 9 0 0 1 18 0z" /><circle
										cx="12"
										cy="10"
										r="3"
									/>
								</svg>
								{customer.city || '—'}
							</div>
						</div>
						<div style="display:flex;gap:4px;flex-shrink:0">
							<Button
								variant="outline"
								size="icon-sm"
								title={i18n.t('common.edit')}
								onclick={() => openDialog(customer)}
							>
								<svg
									width="13"
									height="13"
									viewBox="0 0 24 24"
									fill="none"
									stroke="currentColor"
									stroke-width="2"
								>
									<path d="M11 4H4a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7" /><path
										d="M18.5 2.5a2.121 2.121 0 0 1 3 3L12 15l-4 1 1-4 9.5-9.5z"
									/>
								</svg>
							</Button>
							<Button
								variant="outline"
								size="icon-sm"
								title={i18n.t('common.delete')}
								class="text-[var(--danger)]"
								onclick={() => (deleteConfirm = customer.id)}
							>
								<svg
									width="13"
									height="13"
									viewBox="0 0 24 24"
									fill="none"
									stroke="currentColor"
									stroke-width="2"
								>
									<polyline points="3 6 5 6 21 6" /><path
										d="M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6"
									/>
								</svg>
							</Button>
						</div>
					</div>

					<div class="row" style="gap:var(--s-5);margin-bottom:var(--s-4)">
						<div>
							<div
								style="font-size:10px;font-weight:700;letter-spacing:0.14em;text-transform:uppercase;color:var(--slate);margin-bottom:2px"
							>
								{i18n.t('customers.card.projects')}
							</div>
							<div style="font-family:var(--font-mono);font-size:18px;font-weight:700">
								{projs.length}
							</div>
						</div>
						<div>
							<div
								style="font-size:10px;font-weight:700;letter-spacing:0.14em;text-transform:uppercase;color:var(--slate);margin-bottom:2px"
							>
								{i18n.t('customers.card.booked')}
							</div>
							<div style="font-family:var(--font-mono);font-size:18px;font-weight:700">
								{i18n.formatHoursShort(spentSec)} h
							</div>
						</div>
						<div>
							<div
								style="font-size:10px;font-weight:700;letter-spacing:0.14em;text-transform:uppercase;color:var(--slate);margin-bottom:2px"
							>
								{i18n.t('projects.budget')}
							</div>
							<div style="font-family:var(--font-mono);font-size:18px;font-weight:700">
								{i18n.formatNumber(budgetH)} h
							</div>
						</div>
					</div>

					{#if budgetH > 0}
						<div style="margin-bottom:var(--s-4)">
							<div class="prog">
								<div
									class="prog__fill {pct >= 100 ? 'over' : pct >= 80 ? 'warn' : 'ok'}"
									style="width:{pct}%"
								></div>
							</div>
							<div style="font-size:11px;color:var(--slate);margin-top:4px">
								{i18n.t('customers.budgetUsed', { n: Math.round(pct) })}
							</div>
						</div>
					{/if}

					{#if projs.length > 0}
						<div style="border-top:1px solid var(--line);padding-top:var(--s-3)">
							{#each projs.slice(0, 3) as proj (proj.id)}
								<div class="row" style="justify-content:space-between;padding:4px 0;font-size:12px">
									<a
										href={resolve('/(app)/projects/[id]', { id: proj.id })}
										style="font-weight:600;color:var(--ink);text-decoration:none"
									>
										{proj.title}
									</a>
									<span class="badge badge--grey badge--dot" style="font-size:10px">
										{statusLabel(proj.status)}
									</span>
								</div>
							{/each}
							{#if projs.length > 3}
								<div style="font-size:11px;color:var(--slate);margin-top:4px">
									{i18n.t('customers.moreProjects', { n: projs.length - 3 })}
								</div>
							{/if}
						</div>
					{/if}
				</div>
			</div>
		{/each}
	</div>
</div>

<AppDialog
	bind:open={showModal}
	title={editCustomer ? i18n.t('customers.editTitle') : i18n.t('customers.new')}
	maxWidth="sm:max-w-md"
	wrapBody={false}
>
	<form class="app-dialog__form" method="POST" {@attach customerEnhance}>
		<div class="app-dialog__body" style="display:flex;flex-direction:column;gap:var(--s-4)">
			<Form.Field form={customerFormApi} name="name">
				<Form.Control>
					{#snippet children({ props })}
						<Form.Label>{i18n.t('customers.name')} *</Form.Label>
						<Input
							{...props}
							bind:value={$customerData.name}
							placeholder={i18n.t('customers.namePlaceholder')}
						/>
					{/snippet}
				</Form.Control>
				<Form.FieldErrors />
			</Form.Field>
			<div style="display:grid;grid-template-columns:1fr 1fr;gap:var(--s-3)">
				<Form.Field form={customerFormApi} name="shortName">
					<Form.Control>
						{#snippet children({ props })}
							<Form.Label>{i18n.t('customers.shortName')}</Form.Label>
							<Input
								{...props}
								bind:value={$customerData.shortName}
								placeholder="z. B. SD"
								maxlength={4}
								style="text-transform:uppercase"
							/>
						{/snippet}
					</Form.Control>
					<Form.FieldErrors />
				</Form.Field>
				<Form.Field form={customerFormApi} name="city">
					<Form.Control>
						{#snippet children({ props })}
							<Form.Label>{i18n.t('customers.city')}</Form.Label>
							<Input
								{...props}
								bind:value={$customerData.city}
								placeholder={i18n.t('customers.cityPlaceholder')}
							/>
						{/snippet}
					</Form.Control>
					<Form.FieldErrors />
				</Form.Field>
			</div>
			<Form.Field form={customerFormApi} name="color">
				<Form.Control>
					{#snippet children({ props })}
						<Form.Label>{i18n.t('customers.color')}</Form.Label>
						<div style="display:flex;align-items:center;gap:8px">
							<input
								{...props}
								type="color"
								bind:value={$customerData.color}
								style="width:42px;height:38px;border:1px solid var(--line);border-radius:4px;padding:2px;cursor:pointer"
							/>
							<span style="font-size:12px;color:var(--slate)">{i18n.t('customers.colorHint')}</span>
						</div>
					{/snippet}
				</Form.Control>
			</Form.Field>
			{#if editCustomer}
				<MasterDataHistory
					canRevert={$can('customers:manage')}
					entity="customer"
					id={editCustomer.id}
					onRestored={() => (showModal = false)}
				/>
			{/if}
		</div>
		<div class="app-dialog__footer flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
			<Button type="button" variant="outline" onclick={() => (showModal = false)}>
				{i18n.t('common.cancel')}
			</Button>
			<Button type="submit" variant="default">
				{editCustomer ? i18n.t('common.save') : i18n.t('common.create')}
			</Button>
		</div>
	</form>
</AppDialog>

<ConfirmDialog
	open={deleteConfirm !== null}
	title={i18n.t('customers.deleteTitle')}
	description={i18n.t('customers.deleteBody')}
	onConfirm={remove}
	onCancel={() => (deleteConfirm = null)}
	onDone={() => (deleteConfirm = null)}
/>
