<script lang="ts" module>
	const EMPTY = { label: '', issuer: '', clientId: '', clientSecret: '' };
</script>

<script lang="ts">
	import { page as here } from '$app/state';
	import { untrack } from 'svelte';
	import { toast } from 'svelte-sonner';
	import { errorText } from '#lib/api.js';
	import {
		removeOrgProvider,
		saveOrgProvider,
		useOrgProvider,
		Wish
	} from '#lib/calls/providers.js';
	import ProviderButton from '#lib/components/auth/ProviderButton.svelte';
	import ProviderProblem from '#lib/components/auth/ProviderProblem.svelte';
	import CopyLine from '#lib/components/CopyLine.svelte';
	import FormInput from '#lib/components/FormInput.svelte';
	import PasswordDialog from '#lib/components/PasswordDialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { createForm } from '#lib/form.js';
	import { i18n } from '#lib/i18n/index.js';
	import { refreshAll } from '#lib/refresh.svelte.js';
	import { OrgProviderSchema } from '#lib/schemas/org.js';

	let { data } = $props();

	const provider = $derived(data.page.provider);
	/** Nobody changes the way in from a session that it has opened. */
	const mayChange = $derived(!data.me?.onlyThisOrg);
	let asking = $state<PasswordDialog>();

	/** Asks for the password, makes the change and says so. */
	async function change(title: string, run: (password: string) => Promise<unknown>) {
		const went = await asking!.withPassword(title, run);
		if (!went) return;
		await refreshAll();
		toast.success(i18n.t('settings.saved'));
	}
	const attempt = (made: Promise<unknown>) => made.catch((err) => toast.error(errorText(err)));

	const providerForm = createForm(
		OrgProviderSchema,
		untrack(() => {
			const { label = '', issuer = '', clientId = '' } = data.page.provider ?? {};
			return { label, issuer, clientId, clientSecret: '' };
		}),
		async (values) => {
			await change(i18n.t('signIn.save'), (password) => saveOrgProvider(values, password));
			values.clientSecret = '';
		},
		{ id: 'provider' }
	);
	const { form, enhance, submitting } = providerForm;

	let enabled = $derived(provider?.enabled ?? false);
	let required = $derived(provider?.required ?? false);
	const changed = $derived(
		provider !== null && (enabled !== provider.enabled || required !== provider.required)
	);
	const phase = $derived(
		!provider ? null : provider.enabled ? 'on' : provider.tested ? 'ready' : 'untried'
	);
</script>

<PasswordDialog bind:this={asking} hasPassword={data.me?.hasPassword ?? true} />

<div class="settings-layout">
	<div>
		<ProviderProblem />
		{#if here.url.searchParams.has('tried') && provider?.tested && !provider.enabled}
			<div class="alert alert--success" data-testid="provider-tried">{i18n.t('signIn.tried')}</div>
		{/if}
		{#if !mayChange}
			<div class="alert">{i18n.t('signIn.onlyWhole')}</div>
		{/if}
	</div>

	<section class="card" data-testid="org-provider">
		<div class="card__hd">
			<div>
				<h3 class="card__title">{i18n.t('signIn.title')}</h3>
				<p class="card__sub">{i18n.t('signIn.sub')}</p>
			</div>
			{#if phase}
				<Badge variant={phase === 'on' ? 'default' : 'secondary'} data-testid="provider-state">
					{i18n.t(`signIn.state.${phase}`)}
				</Badge>
			{/if}
		</div>
		{#if !data.page.available}
			<p class="card__sub" data-testid="provider-unavailable">{i18n.t('signIn.unavailable')}</p>
		{:else}
			<form method="POST" class="form-stack" {@attach enhance}>
				<div class="field">
					<div class="field-label">{i18n.t('signIn.redirect')}</div>
					<CopyLine text={data.page.redirect} testId="provider-redirect" />
					<p class="field-hint">{i18n.t('signIn.redirectHint')}</p>
				</div>
				<FormInput
					form={providerForm}
					name="label"
					label={i18n.t('signIn.label')}
					bind:value={$form.label}
					placeholder={i18n.t('signIn.labelPlaceholder')}
				/>
				<FormInput
					form={providerForm}
					name="issuer"
					label={i18n.t('signIn.issuer')}
					bind:value={$form.issuer}
					placeholder="https://login.example.com"
					spellcheck="false"
				/>
				<FormInput
					form={providerForm}
					name="clientId"
					label={i18n.t('signIn.clientId')}
					bind:value={$form.clientId}
					spellcheck="false"
				/>
				<FormInput
					form={providerForm}
					name="clientSecret"
					type="password"
					label={i18n.t('signIn.clientSecret')}
					bind:value={$form.clientSecret}
					placeholder={provider ? i18n.t('signIn.secretKept') : ''}
				/>
				{#if provider}<p class="field-hint">{i18n.t('signIn.changeHint')}</p>{/if}
				<div class="form-actions">
					<Button type="submit" disabled={$submitting || !mayChange}>
						{i18n.t('settings.save')}
					</Button>
				</div>
			</form>
		{/if}
	</section>

	{#if provider && data.page.available}
		<section class="card" data-testid="provider-use">
			<div class="card__hd">
				<div>
					<h3 class="card__title">{i18n.t('signIn.useTitle')}</h3>
					<p class="card__sub">{i18n.t('signIn.useSub')}</p>
				</div>
				{#if mayChange}
					<ProviderButton
						label={provider.label}
						wish={Wish.TRY}
						text={i18n.t('signIn.try')}
						class=""
					/>
				{/if}
			</div>
			<div class="form-stack">
				<div class="switch-row">
					<div>
						<Label for="provider-enabled">{i18n.t('signIn.enabled')}</Label>
						<p class="field-hint">
							{provider.tested ? i18n.t('signIn.enabledHint') : i18n.t('signIn.enabledUntried')}
						</p>
					</div>
					<Switch
						id="provider-enabled"
						bind:checked={
							() => enabled,
							(on) => {
								enabled = on;
								if (!on) required = false;
							}
						}
						disabled={!mayChange || (!provider.tested && !provider.enabled)}
					/>
				</div>
				<div class="switch-row">
					<div>
						<Label for="provider-required">{i18n.t('signIn.required')}</Label>
						<p class="field-hint">{i18n.t('signIn.requiredHint')}</p>
					</div>
					<Switch
						id="provider-required"
						bind:checked={required}
						disabled={!mayChange || !enabled}
					/>
				</div>
				<div class="form-actions">
					<Button
						disabled={!changed}
						data-testid="provider-use-save"
						onclick={() =>
							attempt(
								change(i18n.t('signIn.useTitle'), (password) =>
									useOrgProvider({ enabled, required }, password)
								)
							)}
					>
						{i18n.t('settings.save')}
					</Button>
					<Button
						variant="ghost"
						class="text-[var(--danger)]"
						disabled={!mayChange}
						onclick={() =>
							attempt(
								change(i18n.t('signIn.remove'), removeOrgProvider).then(() => {
									if (!data.page.provider) providerForm.reset({ data: EMPTY });
								})
							)}
					>
						{i18n.t('signIn.remove')}
					</Button>
				</div>
			</div>
		</section>
	{/if}
</div>

<style>
	.switch-row {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--s-4);
	}
</style>
