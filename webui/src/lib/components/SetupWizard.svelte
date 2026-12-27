<script lang="ts">
	import { resolve } from '$app/paths';
	import { untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { refreshAll } from '#lib/refresh.svelte.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import * as Form from '#lib/components/ui/form/index.js';
	import * as Select from '#lib/components/ui/select/index.js';
	import WorktimeFields from '#lib/components/WorktimeFields.svelte';
	import {
		AddActivitySchema,
		SaveCustomerSchema,
		SaveProjectSchema,
		SaveWorktimeSchema
	} from '#lib/schemas/onboarding.js';
	import type { Activity, Customer, Organization, Project } from '#lib/types.js';
	import type { OnboardingVariant } from '#lib/types.js';
	import { createActivity, createCustomer, createProject } from '#lib/calls/master-data.js';
	import { finishSetup, saveWorktime } from '#lib/calls/sign-up.js';
	import { createForm } from '#lib/form.js';
	import { clearFrame } from '#lib/frame.js';
	import { currentUser } from '#lib/store/user.js';
	import { i18n } from '#lib/i18n/index.js';

	let {
		variant,
		organization,
		activities: initialActivities,
		customers: initialCustomers,
		projects: initialProjects
	}: {
		variant: OnboardingVariant;
		organization: Organization | null;
		activities: Activity[];
		customers: Customer[];
		projects: Project[];
	} = $props();

	let step = $state(0);
	let errorMsg = $state('');
	let savedCustomerId = $state<string | null>(null);

	let activities = $derived(initialActivities);
	let customers = $derived(initialCustomers);
	let projects = $derived(initialProjects);

	const COLOR_PRESETS = ['#2B6CB0', '#3D5A73', '#2E7D5B', '#44546A', '#A8312E', '#C58A12'];
	const stepLabels = $derived([
		i18n.t('onboarding.step.welcome'),
		i18n.t('onboarding.step.activities'),
		i18n.t('onboarding.step.customer'),
		i18n.t('onboarding.step.project'),
		i18n.t('onboarding.step.worktime'),
		i18n.t('onboarding.step.done')
	]);

	const customerOptions = $derived(customers.map((c) => ({ value: c.id, label: c.name })));

	/** Says what every refusal of a step says: which one it was. */
	async function attempt(key: string, call: () => Promise<unknown>) {
		errorMsg = '';
		try {
			await call();
		} catch {
			throw new Error(i18n.t(key));
		}
	}

	const activityFormApi = createForm(
		AddActivitySchema,
		{ name: '', color: '#2B6CB0' },
		(activity) =>
			attempt('onboarding.error.createActivity', async () => {
				await createActivity(activity);
				await refreshAll();
			}),
		{ id: 'activity', reset: true, failed: 'name' }
	);
	const {
		form: activityData,
		enhance: activityEnhance,
		submitting: activitySubmitting
	} = activityFormApi;

	/** Whether the step has what it needs and nothing new was typed. */
	function goesOnWith<T>(there: T[], typed: string, nameOf: (one: T) => string) {
		const name = typed.trim();
		return there.length > 0 && (!name || there.some((one) => nameOf(one) === name));
	}

	const customerFormApi = createForm(
		SaveCustomerSchema,
		{ name: '', shortName: '', city: '', color: '#3D5A73' },
		(customer) =>
			attempt('settings.worktime.saveFailed', async () => {
				savedCustomerId = (await createCustomer(customer)).id;
				await refreshAll();
			}),
		{
			id: 'customer',
			failed: 'name',
			done: () => (step = 3),
			// Going on with those there are, also after coming back to this step.
			skip: ({ name }) => goesOnWith(customers, name, (c) => c.name)
		}
	);
	const {
		form: customerData,
		enhance: customerEnhance,
		submitting: customerSubmitting
	} = customerFormApi;

	const projectFormApi = createForm(
		SaveProjectSchema,
		{ title: '', customerId: '' },
		(project) =>
			attempt('settings.worktime.saveFailed', async () => {
				await createProject({ ...project, lead: $currentUser?.id });
				await refreshAll();
			}),
		{
			id: 'project',
			failed: 'title',
			done: () => (step = 4),
			skip: ({ title }) => goesOnWith(projects, title, (p) => p.title)
		}
	);
	const {
		form: projectData,
		enhance: projectEnhance,
		submitting: projectSubmitting
	} = projectFormApi;

	const worktimeFormApi = createForm(
		SaveWorktimeSchema,
		{
			weeklyHoursTarget: untrack(() => organization?.weeklyHoursTarget ?? 40),
			workDays: untrack(() => organization?.workDays ?? [1, 2, 3, 4, 5])
		},
		(worktime) => attempt('settings.worktime.saveFailed', () => saveWorktime(worktime)),
		{ id: 'worktime', failed: (message) => (errorMsg = message), done: () => (step = 5) }
	);
	const {
		form: worktimeData,
		enhance: worktimeEnhance,
		submitting: worktimeSubmitting
	} = worktimeFormApi;

	let completing = $state(false);

	const busy = $derived(
		$activitySubmitting ||
			$customerSubmitting ||
			$projectSubmitting ||
			$worktimeSubmitting ||
			completing
	);

	$effect(() => {
		if (!$projectData.customerId && customerOptions.length > 0) {
			projectFormApi.form.update((data) => ({
				...data,
				customerId: savedCustomerId ?? customerOptions[0].value
			}));
		}
	});

	async function finish(failed: string) {
		completing = true;
		errorMsg = '';
		try {
			await finishSetup();
			clearFrame();
			await goto(resolve('/(app)'));
		} catch {
			errorMsg = i18n.t(failed);
		} finally {
			completing = false;
		}
	}

	function continueFromActivities() {
		errorMsg = '';
		if (activities.length < 1) {
			errorMsg = i18n.t('onboarding.error.minActivity');
			return;
		}
		step = 2;
	}

	function goBack() {
		if (step > 0) step -= 1;
		errorMsg = '';
	}
</script>

<div class="wizard-wrap">
	<div class="wizard-card">
		<div class="brand">
			<span class="name">{i18n.t('app.name')}</span>
			<span class="sub">
				{variant === 'solo'
					? i18n.t('onboarding.workspace.solo')
					: i18n.t('onboarding.workspace.org')}
			</span>
		</div>

		{#if step > 0}
			<div class="steps" aria-label={i18n.t('onboarding.progress')}>
				{#each [1, 2, 3, 4, 5] as n (n)}
					<div
						class={[
							'steps__dot',
							{ 'steps__dot--active': step === n, 'steps__dot--done': step > n }
						]}
						title={stepLabels[n] ?? ''}
					></div>
				{/each}
			</div>
			<p class="step-label">{stepLabels[step]}</p>
		{/if}

		{#if errorMsg}
			<div class="alert">{errorMsg}</div>
		{/if}

		{#if step === 0}
			<h2>
				{variant === 'solo' ? i18n.t('onboarding.welcome.solo') : i18n.t('onboarding.welcome.org')}
			</h2>
			<p class="hint">
				{variant === 'solo'
					? i18n.t('onboarding.welcomeSub.solo')
					: i18n.t('onboarding.welcomeSub.org')}
			</p>
			<p class="hint steps-preview">{i18n.t('onboarding.stepsPreview')}</p>
			<div class="actions">
				<Button type="button" variant="default" onclick={() => (step = 1)} disabled={busy}>
					{i18n.t('onboarding.start')}
				</Button>
				<Button
					type="button"
					variant="ghost"
					onclick={() => finish('onboarding.error.skip')}
					disabled={busy}
				>
					{i18n.t('onboarding.skip')}
				</Button>
			</div>
		{:else if step === 1}
			<h2>{i18n.t('onboarding.step.activities')}</h2>

			{#if activities.length > 0}
				<ul class="chip-list">
					{#each activities as act (act.id)}
						<li class="chip" style="--chip-color: {act.color}">
							<span class="chip__dot"></span>
							{act.name}
						</li>
					{/each}
				</ul>
			{:else}
				<p class="hint">{i18n.t('onboarding.activities.empty')}</p>
			{/if}

			<form method="POST" class="inline-form" {@attach activityEnhance}>
				<Form.Field form={activityFormApi} name="name" class="inline-field">
					<Form.Control>
						{#snippet children({ props })}
							<Input
								{...props}
								bind:value={$activityData.name}
								placeholder={i18n.t('activities.new')}
							/>
						{/snippet}
					</Form.Control>
					<Form.FieldErrors />
				</Form.Field>
				<Form.Field form={activityFormApi} name="color">
					<Form.Control>
						{#snippet children({ props })}
							<input
								{...props}
								type="color"
								bind:value={$activityData.color}
								class="color-picker"
								aria-label={i18n.t('customers.color')}
							/>
						{/snippet}
					</Form.Control>
				</Form.Field>
				<Button type="submit" variant="outline" disabled={busy || !$activityData.name.trim()}>
					{i18n.t('common.add')}
				</Button>
			</form>
			<div class="color-presets">
				{#each COLOR_PRESETS as c (c)}
					<button
						type="button"
						class="color-preset"
						style="background:{c}"
						onclick={() => activityFormApi.form.update((d) => ({ ...d, color: c }))}
						aria-label={i18n.t('customers.color')}
					></button>
				{/each}
			</div>

			<div class="actions actions--footer">
				<Button type="button" variant="default" onclick={continueFromActivities} disabled={busy}>
					{i18n.t('common.continue')}
				</Button>
			</div>
		{:else if step === 2}
			<h2>{i18n.t('onboarding.customer.firstTitle')}</h2>
			<p class="hint">{i18n.t('onboarding.customer.hint')}</p>

			{#if customers.length > 0}
				<div class="existing-box">
					<p class="existing-box__title">{i18n.t('onboarding.existing')}</p>
					<ul class="chip-list">
						{#each customers as c (c.id)}
							<li class="chip" style="--chip-color: {c.color}">{c.name}</li>
						{/each}
					</ul>
					<p class="hint">
						{i18n.t('onboarding.customer.existingHint')}
					</p>
				</div>
			{/if}

			<form method="POST" {@attach customerEnhance}>
				<div class="field">
					<Form.Field form={customerFormApi} name="name">
						<Form.Control>
							{#snippet children({ props })}
								<Form.Label>{i18n.t('customers.name')} *</Form.Label>
								<Input
									{...props}
									bind:value={$customerData.name}
									placeholder={i18n.t('onboarding.customer.namePlaceholder')}
								/>
							{/snippet}
						</Form.Control>
						<Form.FieldErrors />
					</Form.Field>
				</div>
				<div class="field-row">
					<div class="field">
						<Form.Field form={customerFormApi} name="shortName">
							<Form.Control>
								{#snippet children({ props })}
									<Form.Label>{i18n.t('customers.shortName')}</Form.Label>
									<Input
										{...props}
										bind:value={$customerData.shortName}
										placeholder={i18n.t('onboarding.customer.shortPlaceholder')}
										maxlength={4}
									/>
								{/snippet}
							</Form.Control>
							<Form.FieldErrors />
						</Form.Field>
					</div>
					<div class="field">
						<Form.Field form={customerFormApi} name="city">
							<Form.Control>
								{#snippet children({ props })}
									<Form.Label>{i18n.t('customers.city')}</Form.Label>
									<Input {...props} bind:value={$customerData.city} placeholder="Berlin" />
								{/snippet}
							</Form.Control>
							<Form.FieldErrors />
						</Form.Field>
					</div>
				</div>
				<div class="field">
					<Form.Field form={customerFormApi} name="color">
						<Form.Control>
							{#snippet children({ props })}
								<Form.Label>{i18n.t('customers.color')}</Form.Label>
								<input
									{...props}
									type="color"
									bind:value={$customerData.color}
									class="color-picker-lg"
								/>
							{/snippet}
						</Form.Control>
					</Form.Field>
				</div>

				<div class="actions actions--footer">
					<Button type="button" variant="outline" onclick={goBack} disabled={busy}>
						{i18n.t('common.back')}
					</Button>
					<Button type="submit" variant="default" disabled={busy}>
						{#if busy}{i18n.t('common.saving')}{:else}{i18n.t('common.continue')}{/if}
					</Button>
				</div>
			</form>
		{:else if step === 3}
			<h2>{i18n.t('onboarding.project.firstTitle')}</h2>
			<p class="hint">
				{i18n.t('onboarding.project.hint')}
			</p>

			{#if projects.length > 0}
				<div class="existing-box">
					<p class="existing-box__title">{i18n.t('onboarding.existing')}</p>
					<ul class="chip-list">
						{#each projects as p (p.id)}
							<li class="chip">{p.title}</li>
						{/each}
					</ul>
				</div>
			{/if}

			<form method="POST" {@attach projectEnhance}>
				<div class="field">
					<Form.Field form={projectFormApi} name="title">
						<Form.Control>
							{#snippet children({ props })}
								<Form.Label>{i18n.t('onboarding.projectTitleLabel')} *</Form.Label>
								<Input
									{...props}
									bind:value={$projectData.title}
									placeholder={i18n.t('projects.titlePlaceholder')}
								/>
							{/snippet}
						</Form.Control>
						<Form.FieldErrors />
					</Form.Field>
				</div>
				{#if customerOptions.length > 0}
					<div class="field">
						<Form.Field form={projectFormApi} name="customerId">
							<Select.Root
								type="single"
								bind:value={$projectData.customerId}
								items={customerOptions}
							>
								<Form.Control>
									{#snippet children({ props })}
										<Form.Label>{i18n.t('projects.customer')} *</Form.Label>
										<Select.Trigger {...props} class="w-full">
											<Select.Value placeholder={i18n.t('onboarding.project.pickCustomer')} />
										</Select.Trigger>
									{/snippet}
								</Form.Control>
								<Select.Content>
									{#each customers as c (c.id)}
										<Select.Item value={c.id} label={c.name} />
									{/each}
								</Select.Content>
							</Select.Root>
							<Form.FieldErrors />
						</Form.Field>
					</div>
				{/if}

				<div class="actions actions--footer">
					<Button type="button" variant="outline" onclick={goBack} disabled={busy}>
						{i18n.t('common.back')}
					</Button>
					<Button type="submit" variant="default" disabled={busy}>
						{#if busy}{i18n.t('common.saving')}{:else}{i18n.t('common.continue')}{/if}
					</Button>
				</div>
			</form>
		{:else if step === 4}
			<h2>{i18n.t('onboarding.step.worktime')}</h2>
			<p class="hint">{i18n.t('onboarding.worktime.hint')}</p>

			<form method="POST" {@attach worktimeEnhance}>
				<WorktimeFields
					form={worktimeFormApi}
					formData={worktimeData}
					weeklyId="onboard-weekly-h"
				/>

				<div class="actions actions--footer">
					<Button type="button" variant="outline" onclick={goBack} disabled={busy}>
						{i18n.t('common.back')}
					</Button>
					<Button type="submit" variant="default" disabled={busy}>
						{#if busy}{i18n.t('common.saving')}{:else}{i18n.t('common.continue')}{/if}
					</Button>
				</div>
			</form>
		{:else if step === 5}
			<h2>{i18n.t('onboarding.done.title')}</h2>
			<p class="hint">
				{i18n.t('onboarding.done.hint')}
			</p>
			<ul class="summary">
				<li>
					{i18n.t(activities.length === 1 ? 'activities.countOne' : 'activities.countMany', {
						n: activities.length
					})}
				</li>
				<li>
					{i18n.t(customers.length === 1 ? 'customers.countOne' : 'customers.countMany', {
						n: customers.length
					})}
				</li>
				<li>
					{i18n.t(projects.length === 1 ? 'projects.countOne' : 'projects.countMany', {
						n: projects.length
					})}
				</li>
				<li>
					{i18n.t('onboarding.done.worktime', {
						h: i18n.formatNumber($worktimeData.weeklyHoursTarget),
						n: $worktimeData.workDays.length
					})}
				</li>
			</ul>

			<div class="actions actions--footer">
				<Button
					type="button"
					variant="default"
					onclick={() => finish('onboarding.error.finish')}
					disabled={busy}
				>
					{#if busy}{i18n.t('common.saving')}{:else}{i18n.t('onboarding.done.goDashboard')}{/if}
				</Button>
			</div>
		{/if}
	</div>
</div>

<style>
	.wizard-wrap {
		min-height: 100dvh;
		display: flex;
		align-items: center;
		justify-content: center;
		background: #0f0f14;
		padding: 24px 16px;
	}

	.wizard-card {
		width: 100%;
		max-width: 520px;
		background: #1a1a24;
		border: 1px solid rgba(255, 255, 255, 0.08);
		border-radius: 12px;
		padding: 36px 32px;
		box-shadow: 0 24px 64px rgba(0, 0, 0, 0.5);
	}

	.brand {
		display: flex;
		align-items: baseline;
		gap: 8px;
		margin-bottom: 24px;
	}
	.brand .name {
		font-size: 18px;
		font-weight: 700;
		color: #fff;
	}
	.brand .sub {
		font-size: 12px;
		color: rgba(255, 255, 255, 0.35);
		text-transform: uppercase;
		letter-spacing: 0.08em;
	}

	.steps {
		display: flex;
		gap: 8px;
		margin-bottom: 8px;
	}
	.steps__dot {
		flex: 1;
		height: 4px;
		border-radius: 2px;
		background: rgba(255, 255, 255, 0.12);
	}
	.steps__dot--active {
		background: #2b6cb0;
	}
	.steps__dot--done {
		background: #2e7d5b;
	}

	.step-label {
		font-size: 11px;
		text-transform: uppercase;
		letter-spacing: 0.08em;
		color: rgba(255, 255, 255, 0.4);
		margin: 0 0 16px;
	}

	h2 {
		font-size: 22px;
		font-weight: 700;
		color: #fff;
		margin: 0 0 8px;
	}

	.hint {
		font-size: 13px;
		color: rgba(255, 255, 255, 0.45);
		margin: 0 0 20px;
		line-height: 1.5;
	}

	.steps-preview {
		font-family: var(--font-mono, monospace);
		font-size: 12px;
	}

	.alert {
		background: rgba(168, 49, 46, 0.2);
		border: 1px solid rgba(168, 49, 46, 0.4);
		color: #e88;
		border-radius: 6px;
		padding: 10px 14px;
		font-size: 13px;
		margin-bottom: 16px;
	}

	.actions {
		display: flex;
		flex-direction: column;
		gap: 10px;
		margin-top: 8px;
	}
	.actions--footer {
		flex-direction: row;
		justify-content: flex-end;
		margin-top: 24px;
		padding-top: 16px;
		border-top: 1px solid rgba(255, 255, 255, 0.08);
	}

	.chip-list {
		list-style: none;
		padding: 0;
		margin: 0 0 16px;
		display: flex;
		flex-wrap: wrap;
		gap: 8px;
	}
	.chip {
		display: flex;
		align-items: center;
		gap: 6px;
		padding: 6px 12px;
		border-radius: 999px;
		background: rgba(255, 255, 255, 0.06);
		color: #fff;
		font-size: 13px;
		font-weight: 600;
	}
	.chip__dot {
		width: 8px;
		height: 8px;
		border-radius: 50%;
		background: var(--chip-color, #2b6cb0);
	}

	.inline-form {
		display: flex;
		gap: 8px;
		align-items: flex-start;
		flex-wrap: wrap;
		margin-bottom: 10px;
	}

	:global(.inline-field) {
		flex: 1;
		min-width: 160px;
	}

	.color-picker {
		width: 40px;
		height: 40px;
		border: none;
		border-radius: 8px;
		cursor: pointer;
		background: none;
	}
	.color-picker-lg {
		width: 48px;
		height: 40px;
		border: 1px solid rgba(255, 255, 255, 0.15);
		border-radius: 8px;
		cursor: pointer;
	}

	.color-presets {
		display: flex;
		gap: 6px;
		margin-bottom: 8px;
	}
	.color-preset {
		width: 24px;
		height: 24px;
		border-radius: 50%;
		border: 2px solid transparent;
		cursor: pointer;
	}
	.color-preset:hover {
		border-color: rgba(255, 255, 255, 0.5);
	}

	.field {
		margin-bottom: 14px;
	}
	.field-row {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 12px;
	}

	.existing-box {
		background: rgba(255, 255, 255, 0.04);
		border-radius: 8px;
		padding: 12px 14px;
		margin-bottom: 16px;
	}
	.existing-box__title {
		font-size: 11px;
		text-transform: uppercase;
		letter-spacing: 0.06em;
		color: rgba(255, 255, 255, 0.4);
		margin: 0 0 8px;
	}

	.summary {
		margin: 0;
		padding: 0 0 0 18px;
		color: rgba(255, 255, 255, 0.7);
		font-size: 14px;
		line-height: 1.8;
	}

	:global(.wizard-card .field label),
	:global(.wizard-card [data-slot='form-label']) {
		color: rgba(255, 255, 255, 0.5);
		font-size: 12px;
	}
	:global(.wizard-card [data-slot='input']),
	:global(.wizard-card input[type='number']),
	:global(.wizard-card [data-slot='select-trigger']) {
		background: rgba(255, 255, 255, 0.05);
		border-color: rgba(255, 255, 255, 0.1);
		color: #fff;
	}
	:global(.wizard-card [data-slot='form-field-errors']) {
		color: #e88;
		font-size: 12px;
	}
	:global(.wizard-card .field-hint) {
		color: rgba(255, 255, 255, 0.35);
		font-size: 12px;
		margin-top: 6px;
	}
</style>
