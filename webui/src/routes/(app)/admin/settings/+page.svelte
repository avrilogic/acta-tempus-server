<script lang="ts">
	import { resolve } from '$app/paths';
	import { untrack } from 'svelte';
	import { toast } from 'svelte-sonner';
	import { updatePlatformSettings } from '#lib/calls/admin.js';
	import { PlatformSettingsSchema } from '#lib/schemas/platform.js';
	import * as Form from '#lib/components/ui/form/index.js';
	import * as Select from '#lib/components/ui/select/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { i18n } from '#lib/i18n/index.js';
	import { formatBytes } from '#lib/files.js';
	import { createForm } from '#lib/form.js';
	import { refreshAll } from '#lib/refresh.svelte.js';

	let { data } = $props();

	const settingsForm = createForm(
		PlatformSettingsSchema,
		untrack(() => data.settings),
		async (settings) => {
			await updatePlatformSettings(settings);
			await refreshAll();
		},
		{ done: () => toast.success(i18n.t('adminSettings.saved')) }
	);
	const { form, enhance, submitting } = settingsForm;

	const registrationItems = $derived.by(() => {
		void i18n.locale;
		return [
			{ value: 'open', label: i18n.t('adminSettings.registration.open') },
			{ value: 'invite', label: i18n.t('adminSettings.registration.invite') }
		];
	});
	const registrationLabel = $derived(
		registrationItems.find((i) => i.value === $form.registration)?.label
	);
</script>

<div class="page">
	<div class="page__header">
		<div>
			<h1 class="page__title">{i18n.t('adminSettings.title')}</h1>
			<p class="page__sub">{i18n.t('adminSettings.subtitle')}</p>
		</div>
	</div>

	<form method="POST" {@attach enhance} class="settings-stack">
		<section class="card">
			<div class="card__hd">
				<div>
					<h3 class="card__title">{i18n.t('adminSettings.registrationTitle')}</h3>
					<p class="card__sub">{i18n.t('adminSettings.registrationSub')}</p>
				</div>
			</div>
			<div class="card__body">
				<Form.Field form={settingsForm} name="registration">
					<Select.Root type="single" bind:value={$form.registration} items={registrationItems}>
						<Form.Control>
							{#snippet children({ props })}
								<Form.Label>{i18n.t('adminSettings.registrationMode')}</Form.Label>
								<Select.Trigger {...props} class="w-full sm:w-80">
									{registrationLabel}
								</Select.Trigger>
							{/snippet}
						</Form.Control>
						<Select.Content>
							{#each registrationItems as item (item.value)}
								<Select.Item value={item.value} label={item.label} />
							{/each}
						</Select.Content>
					</Select.Root>
					<Form.Description>{i18n.t('adminSettings.registrationHint')}</Form.Description>
					<Form.FieldErrors />
				</Form.Field>
				<Form.Field form={settingsForm} name="orgSeats" class="mt-5 grid gap-1 space-y-0">
					<Form.Control>
						{#snippet children({ props })}
							<Form.Label>{i18n.t('adminSettings.orgSeats')}</Form.Label>
							<Input {...props} type="number" min="0" bind:value={$form.orgSeats} class="sm:w-80" />
						{/snippet}
					</Form.Control>
					<Form.Description>{i18n.t('adminSettings.orgSeatsHint')}</Form.Description>
					<Form.FieldErrors />
				</Form.Field>
			</div>
		</section>

		<section class="card">
			<div class="card__hd">
				<div>
					<h3 class="card__title">{i18n.t('adminSettings.uploadsTitle')}</h3>
					<p class="card__sub">{i18n.t('adminSettings.uploadsSub')}</p>
				</div>
				<Badge variant="secondary" data-testid="storage-used">
					{i18n.t('adminSettings.storageUsed', { size: formatBytes(data.storageBytes) })}
				</Badge>
			</div>
			<div class="card__body" style="display:flex;flex-direction:column;gap:var(--s-5)">
				<Form.Field form={settingsForm} name="uploadsEnabled">
					<Form.Control>
						{#snippet children({ props })}
							<div class="switch-row">
								<div>
									<Form.Label>{i18n.t('adminSettings.uploadsEnabled')}</Form.Label>
									<Form.Description>{i18n.t('adminSettings.uploadsEnabledHint')}</Form.Description>
								</div>
								<Switch {...props} bind:checked={$form.uploadsEnabled} />
							</div>
						{/snippet}
					</Form.Control>
				</Form.Field>
				<div class="grid-2">
					<Form.Field form={settingsForm} name="uploadMaxMb">
						<Form.Control>
							{#snippet children({ props })}
								<Form.Label>{i18n.t('adminSettings.uploadMaxMb')}</Form.Label>
								<Input {...props} type="number" min="1" max="100" bind:value={$form.uploadMaxMb} />
							{/snippet}
						</Form.Control>
						<Form.Description>{i18n.t('adminSettings.uploadMaxMbHint')}</Form.Description>
						<Form.FieldErrors />
					</Form.Field>
					<Form.Field form={settingsForm} name="orgQuotaMb">
						<Form.Control>
							{#snippet children({ props })}
								<Form.Label>{i18n.t('adminSettings.orgQuotaMb')}</Form.Label>
								<Input {...props} type="number" min="0" bind:value={$form.orgQuotaMb} />
							{/snippet}
						</Form.Control>
						<Form.Description>{i18n.t('adminSettings.orgQuotaMbHint')}</Form.Description>
						<Form.FieldErrors />
					</Form.Field>
				</div>
				{#if data.overrides.length > 0}
					<div>
						<div class="field-label">{i18n.t('adminSettings.overrides')}</div>
						<ul class="override-list">
							{#each data.overrides as org (org.id)}
								<li>
									<a href={resolve('/(app)/admin/organizations/[id]', { id: org.id })}>
										{org.name}
									</a>
									<Badge variant={org.uploads ? 'secondary' : 'destructive'}>
										{org.uploads
											? i18n.t('adminSettings.override.on')
											: i18n.t('adminSettings.override.off')}
									</Badge>
								</li>
							{/each}
						</ul>
					</div>
				{/if}
			</div>
		</section>

		<section class="card">
			<div class="card__hd">
				<div>
					<h3 class="card__title">{i18n.t('adminSettings.mcpTitle')}</h3>
					<p class="card__sub">{i18n.t('adminSettings.mcpSub')}</p>
				</div>
			</div>
			<div class="card__body" style="display:flex;flex-direction:column;gap:var(--s-5)">
				<Form.Field form={settingsForm} name="mcpEnabled">
					<Form.Control>
						{#snippet children({ props })}
							<div class="switch-row">
								<div>
									<Form.Label>{i18n.t('adminSettings.mcpEnabled')}</Form.Label>
									<Form.Description>{i18n.t('adminSettings.mcpEnabledHint')}</Form.Description>
								</div>
								<Switch
									{...props}
									bind:checked={$form.mcpEnabled}
									data-testid="admin-mcp-enabled"
								/>
							</div>
						{/snippet}
					</Form.Control>
				</Form.Field>
			</div>
		</section>

		<section class="card" data-testid="admin-reports-card">
			<div class="card__hd">
				<div>
					<h3 class="card__title">{i18n.t('adminSettings.reportsTitle')}</h3>
					<p class="card__sub">{i18n.t('adminSettings.reportsSub')}</p>
				</div>
			</div>
			<div class="card__body" style="display:flex;flex-direction:column;gap:var(--s-5)">
				<Form.Field form={settingsForm} name="agentReportsEnabled">
					<Form.Control>
						{#snippet children({ props })}
							<div class="switch-row">
								<div>
									<Form.Label>{i18n.t('adminSettings.agentReportsEnabled')}</Form.Label>
									<Form.Description>{i18n.t('adminSettings.agentReportsHint')}</Form.Description>
								</div>
								<Switch
									{...props}
									bind:checked={$form.agentReportsEnabled}
									data-testid="agent-reports-enabled"
								/>
							</div>
						{/snippet}
					</Form.Control>
				</Form.Field>
				<Form.Field form={settingsForm} name="personReportsEnabled">
					<Form.Control>
						{#snippet children({ props })}
							<div class="switch-row">
								<div>
									<Form.Label>{i18n.t('adminSettings.personReportsEnabled')}</Form.Label>
									<Form.Description>{i18n.t('adminSettings.personReportsHint')}</Form.Description>
								</div>
								<Switch
									{...props}
									bind:checked={$form.personReportsEnabled}
									data-testid="person-reports-enabled"
								/>
							</div>
						{/snippet}
					</Form.Control>
				</Form.Field>
			</div>
		</section>

		<div>
			<Button type="submit" disabled={$submitting}>{i18n.t('common.save')}</Button>
		</div>
	</form>
</div>

<style>
	.settings-stack {
		display: flex;
		flex-direction: column;
		gap: var(--s-5);
		max-width: 760px;
	}
	.card__body {
		padding: var(--s-5);
	}
	.switch-row {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--s-4);
	}
	.grid-2 {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
		gap: var(--s-4);
	}
	.field-label {
		font-size: 12px;
		font-weight: 600;
		color: var(--slate);
		margin-bottom: 6px;
	}
	.override-list {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 6px;
	}
	.override-list li {
		display: flex;
		align-items: center;
		justify-content: space-between;
		font-size: 13px;
	}
	.override-list a {
		color: var(--ink);
		font-weight: 600;
		text-decoration: none;
	}
</style>
