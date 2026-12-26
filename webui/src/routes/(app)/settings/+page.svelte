<script lang="ts">
	import { untrack } from 'svelte';
	import { toast } from 'svelte-sonner';
	import { errorMessage } from '#lib/api.js';
	import {
		deleteLogo,
		updateAgentAccess,
		updateBranding,
		updateGeneral,
		uploadLogo
	} from '#lib/calls/organization.js';
	import FormInput from '#lib/components/FormInput.svelte';
	import OrgAddress from '#lib/components/OrgAddress.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import * as Form from '#lib/components/ui/form/index.js';
	import * as Select from '#lib/components/ui/select/index.js';
	import { formatBytes } from '#lib/files.js';
	import { createForm } from '#lib/form.js';
	import { i18n, APP_LOCALES } from '#lib/i18n/index.js';
	import { refreshAll } from '#lib/refresh.svelte.js';
	import { OrgAgentSchema, OrgBrandingSchema, OrgGeneralSchema } from '#lib/schemas/org.js';

	let { data } = $props();

	const stored = untrack(() => data.organization);

	async function saved() {
		toast.success(i18n.t('settings.saved'));
		await refreshAll();
	}

	const generalForm = createForm(
		OrgGeneralSchema,
		{
			name: stored.name,
			slug: stored.slug,
			defaultLocale: stored.defaultLocale,
			screenshotsEnabled: stored.screenshotsEnabled
		},
		updateGeneral,
		{ id: 'general', done: saved }
	);
	const { form: general, enhance: generalEnhance, submitting: generalSubmitting } = generalForm;

	const brandingForm = createForm(
		OrgBrandingSchema,
		{ primaryColor: stored.primaryColor, secondaryColor: stored.secondaryColor },
		updateBranding,
		{ id: 'branding', done: saved }
	);
	const { form: branding, enhance: brandingEnhance, submitting: brandingSubmitting } = brandingForm;

	const agentForm = createForm(
		OrgAgentSchema,
		{ agentAccess: stored.agentAccess, agentWriteWindowMax: stored.agentWriteWindowMax },
		updateAgentAccess,
		{ id: 'agent', done: saved }
	);
	const { form: agent, enhance: agentEnhance, submitting: agentSubmitting } = agentForm;

	const localeItems = $derived(
		APP_LOCALES.map((loc) => ({ value: loc, label: i18n.t(`common.locale.${loc}`) }))
	);
	const localeLabel = $derived(localeItems.find((l) => l.value === $general.defaultLocale)?.label);

	// Logo: follows the server data but can be set right after an upload.
	let logoSrc = $derived(data.organization.logoPath ? '/api/org/logo' : null);
	let logoUploading = $state(false);
	let logoError = $state('');
	let fileInput = $state<HTMLInputElement | null>(null);

	async function handleLogoUpload(e: Event & { currentTarget: HTMLInputElement }) {
		const file = e.currentTarget.files?.[0];
		if (!file) return;
		logoError = '';
		logoUploading = true;
		try {
			await uploadLogo(file);
			await refreshAll();
			// The address stays the same: past the browser's cache.
			logoSrc = `/api/org/logo?t=${Date.now()}`;
		} catch (err) {
			logoError = errorMessage(err, i18n.t('common.uploadFailed'));
		} finally {
			logoUploading = false;
			if (fileInput) fileInput.value = '';
		}
	}

	async function handleLogoRemove() {
		logoError = '';
		try {
			await deleteLogo();
			await refreshAll();
		} catch (err) {
			logoError = errorMessage(err, i18n.t('common.error'));
		}
	}

	const uploads = $derived(data.uploads);
	const quotaPercent = $derived(
		uploads && uploads.quotaBytes > 0
			? Math.min(100, Math.round((uploads.usedBytes / uploads.quotaBytes) * 100))
			: null
	);
</script>

<div class="settings-layout">
	<!-- ORGANISATION -->
	<section class="card">
		<div class="card__hd">
			<div>
				<h3 class="card__title">{i18n.t('settings.org')}</h3>
				<p class="card__sub">{i18n.t('settings.orgSub')}</p>
			</div>
		</div>
		<form method="POST" class="form-stack card__pad" {@attach generalEnhance}>
			<FormInput
				fieldClass=""
				form={generalForm}
				name="name"
				label={i18n.t('settings.orgName')}
				bind:value={$general.name}
			/>
			<Form.Field form={generalForm} name="slug">
				<Form.Control>
					{#snippet children({ props })}
						<Form.Label>{i18n.t('settings.orgSlug')}</Form.Label>
						<Input
							{...props}
							bind:value={$general.slug}
							placeholder={i18n.t('settings.slugPlaceholder')}
						/>
					{/snippet}
				</Form.Control>
				<Form.Description>{i18n.t('settings.slugHint')}</Form.Description>
				<Form.FieldErrors />
			</Form.Field>
			<div class="field">
				<div class="field-label">{i18n.t('settings.address')}</div>
				<OrgAddress slug={data.organization.slug} />
				<div class="text-sm text-muted-foreground">{i18n.t('settings.addressHint')}</div>
			</div>
			<Form.Field form={generalForm} name="defaultLocale">
				<Select.Root type="single" bind:value={$general.defaultLocale} items={localeItems}>
					<Form.Control>
						{#snippet children({ props })}
							<Form.Label>{i18n.t('settings.defaultLocale')}</Form.Label>
							<Select.Trigger {...props} class="w-full">{localeLabel}</Select.Trigger>
						{/snippet}
					</Form.Control>
					<Select.Content>
						{#each localeItems as loc (loc.value)}
							<Select.Item value={loc.value} label={loc.label} />
						{/each}
					</Select.Content>
				</Select.Root>
				<Form.Description>{i18n.t('settings.defaultLocaleHint')}</Form.Description>
			</Form.Field>
			<Form.Field form={generalForm} name="screenshotsEnabled">
				<Form.Control>
					{#snippet children({ props })}
						<div class="switch-row">
							<div>
								<Form.Label>{i18n.t('settings.screenshots')}</Form.Label>
								<Form.Description>{i18n.t('settings.screenshotsHint')}</Form.Description>
							</div>
							<Switch {...props} bind:checked={$general.screenshotsEnabled} />
						</div>
					{/snippet}
				</Form.Control>
			</Form.Field>
			<div class="form-actions">
				<Button type="submit" disabled={$generalSubmitting}>{i18n.t('settings.save')}</Button>
			</div>
		</form>
	</section>

	<!-- AGENT ACCESS (specs/013) -->
	<section class="card" id="agent-access" data-testid="org-agent">
		<div class="card__hd">
			<div>
				<h3 class="card__title">{i18n.t('settings.agent.title')}</h3>
				<p class="card__sub">{i18n.t('settings.agent.sub')}</p>
			</div>
		</div>
		<form method="POST" class="form-stack card__pad" {@attach agentEnhance}>
			<Form.Field form={agentForm} name="agentAccess">
				<Form.Control>
					{#snippet children({ props })}
						<div class="switch-row">
							<div>
								<Form.Label>{i18n.t('settings.agent.access')}</Form.Label>
								<Form.Description>{i18n.t('settings.agent.offHint')}</Form.Description>
							</div>
							<Switch {...props} bind:checked={$agent.agentAccess} data-testid="org-agent-access" />
						</div>
					{/snippet}
				</Form.Control>
			</Form.Field>
			<Form.Field form={agentForm} name="agentWriteWindowMax">
				<Form.Control>
					{#snippet children({ props })}
						<Form.Label>{i18n.t('settings.agent.window')}</Form.Label>
						<Input
							{...props}
							type="number"
							min={0}
							max={90}
							class="w-24"
							bind:value={$agent.agentWriteWindowMax}
							data-testid="org-agent-window"
						/>
					{/snippet}
				</Form.Control>
				<Form.Description>{i18n.t('settings.agent.windowHint')}</Form.Description>
				<Form.FieldErrors />
			</Form.Field>
			<div class="form-actions">
				<Button type="submit" disabled={$agentSubmitting} data-testid="org-agent-save">
					{i18n.t('settings.save')}
				</Button>
			</div>
		</form>
	</section>

	<!-- BRANDING -->
	<section class="card">
		<div class="card__hd">
			<div>
				<h3 class="card__title">{i18n.t('settings.branding')}</h3>
				<p class="card__sub">{i18n.t('settings.brandingSub')}</p>
			</div>
		</div>
		<div class="branding-section card__pad">
			<div class="field">
				<Label>{i18n.t('settings.logo')}</Label>
				<div class="logo-row">
					<div class="logo-preview">
						{#if logoSrc}
							<img src={logoSrc} alt={i18n.t('settings.logoAlt')} class="logo-preview__img" />
						{:else}
							<div class="logo-preview__empty">{i18n.t('settings.logoNone')}</div>
						{/if}
					</div>
					<div class="logo-actions">
						<input
							bind:this={fileInput}
							type="file"
							accept="image/png,image/jpeg,image/webp"
							hidden
							onchange={handleLogoUpload}
						/>
						<Button
							type="button"
							variant="outline"
							onclick={() => fileInput?.click()}
							disabled={logoUploading}
						>
							{logoUploading ? i18n.t('settings.logoUploading') : i18n.t('settings.logoUpload')}
						</Button>
						{#if logoSrc}
							<Button type="button" variant="ghost" onclick={handleLogoRemove}>
								{i18n.t('settings.logoRemove')}
							</Button>
						{/if}
					</div>
				</div>
				{#if logoError}
					<p class="field-hint" style="color:var(--danger)">{logoError}</p>
				{/if}
				<p class="field-hint">{i18n.t('settings.logoHint')}</p>
			</div>

			<form method="POST" class="form-stack" {@attach brandingEnhance}>
				<div class="color-row">
					{#each [['primaryColor', 'settings.primaryColor', 'settings.primaryColorHint'], ['secondaryColor', 'settings.secondaryColor', 'settings.secondaryColorHint']] as const as [field, label, hint] (field)}
						<Form.Field form={brandingForm} name={field} class="color-field">
							<Form.Control>
								{#snippet children({ props })}
									<Form.Label>{i18n.t(label)}</Form.Label>
									<div class="color-input-group">
										<input
											type="color"
											bind:value={$branding[field]}
											class="color-swatch"
											aria-label={i18n.t(label)}
										/>
										<Input
											{...props}
											bind:value={$branding[field]}
											maxlength={7}
											class="font-mono"
										/>
									</div>
								{/snippet}
							</Form.Control>
							<Form.Description>{i18n.t(hint)}</Form.Description>
							<Form.FieldErrors />
						</Form.Field>
					{/each}
				</div>
				<div class="form-actions">
					<Button type="submit" disabled={$brandingSubmitting}>
						{i18n.t('settings.saveColors')}
					</Button>
				</div>
			</form>
		</div>
	</section>

	<!-- FILES (read-only: platform admins decide, P2) -->
	{#if uploads}
		<section class="card" data-testid="org-uploads">
			<div class="card__hd">
				<div>
					<h3 class="card__title">{i18n.t('settings.uploadsTitle')}</h3>
					<p class="card__sub">{i18n.t('settings.uploadsSub')}</p>
				</div>
				<Badge variant={uploads.enabled ? 'secondary' : 'destructive'}>
					{uploads.enabled ? i18n.t('settings.uploadsOn') : i18n.t('settings.uploadsOff')}
				</Badge>
			</div>
			<div class="card__pad" style="display:flex;flex-direction:column;gap:10px;font-size:13px">
				<div>
					{i18n.t('settings.uploadsMax', { size: formatBytes(uploads.maxFileBytes) })}
				</div>
				<div>
					{#if uploads.quotaBytes > 0}
						{i18n.t('settings.uploadsUsage', {
							used: formatBytes(uploads.usedBytes),
							quota: formatBytes(uploads.quotaBytes)
						})}
						<div class="quota-bar" role="progressbar" aria-valuenow={quotaPercent ?? 0}>
							<span style="width:{quotaPercent}%"></span>
						</div>
					{:else}
						{i18n.t('settings.uploadsUsageUnlimited', { used: formatBytes(uploads.usedBytes) })}
					{/if}
				</div>
				{#if !uploads.enabled}
					<p class="field-hint">{i18n.t('settings.uploadsOffHint')}</p>
				{/if}
			</div>
		</section>
	{/if}
</div>

<style>
	.card__pad {
		padding: var(--s-4) var(--s-5) var(--s-5);
	}
	.switch-row {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--s-4);
	}
	.branding-section {
		display: flex;
		flex-direction: column;
		gap: 20px;
	}
	.logo-row {
		display: flex;
		align-items: center;
		gap: 16px;
		margin-top: 6px;
		flex-wrap: wrap;
	}
	.logo-preview {
		width: 120px;
		height: 56px;
		border: 1px solid var(--line);
		border-radius: var(--r-2);
		display: flex;
		align-items: center;
		justify-content: center;
		background: var(--paper-2);
		overflow: hidden;
		flex-shrink: 0;
	}
	.logo-preview__img {
		max-width: 100%;
		max-height: 100%;
		object-fit: contain;
	}
	.logo-preview__empty {
		font-size: 12px;
		color: var(--mute);
	}
	.logo-actions {
		display: flex;
		gap: 8px;
		flex-wrap: wrap;
	}
	.color-row {
		display: flex;
		gap: 16px;
		flex-wrap: wrap;
	}
	.color-row :global(.color-field) {
		flex: 1;
		min-width: 220px;
	}
	.color-input-group {
		display: flex;
		align-items: center;
		gap: 8px;
	}
	.color-swatch {
		width: 36px;
		height: 36px;
		border: 1px solid var(--line);
		border-radius: var(--r-2);
		padding: 2px;
		cursor: pointer;
		background: none;
		flex-shrink: 0;
	}
	.quota-bar {
		height: 6px;
		border-radius: 999px;
		background: var(--bg-sub);
		margin-top: 6px;
		overflow: hidden;
	}
	.quota-bar span {
		display: block;
		height: 100%;
		background: var(--wine);
	}
</style>
