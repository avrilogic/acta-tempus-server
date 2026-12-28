<script lang="ts">
	import { untrack } from 'svelte';
	import { toast } from 'svelte-sonner';
	import AppDialog from '#lib/components/AppDialog.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import * as Select from '#lib/components/ui/select/index.js';
	import { errorMessage } from '#lib/api.js';
	import {
		createApiKey,
		updateApiKey,
		type ApiKey,
		type KeyOrganisation
	} from '#lib/calls/agents.js';
	import { i18n } from '#lib/i18n/index.js';
	import type { ApiKeyScope } from '#lib/types.js';

	/**
	 * Create or edit an API key (specs/013 contracts/ui.md). The organisation
	 * and the expiry are fixed once the key exists; name, rights and the write
	 * window can change.
	 */
	let {
		organisations,
		existing = null,
		onClose,
		onCreated,
		onSaved
	}: {
		organisations: KeyOrganisation[];
		existing?: ApiKey | null;
		onClose: () => void;
		onCreated?: (created: { key: string; name: string }) => void;
		onSaved?: () => void;
	} = $props();

	const EXPIRY = [30, 90, 180, 365];
	const NEVER = 'never';

	// The form starts from the key (or the defaults) and is then the user's.
	const start = untrack(() => ({
		name: existing?.name ?? '',
		orgId: existing?.orgId ?? organisations.find((o) => o.allowed)?.id ?? '',
		describe: existing ? existing.scopes.includes('describe') : true,
		book: existing ? existing.scopes.includes('book') : false,
		clock: existing ? existing.scopes.includes('clock') : false,
		computer: existing ? existing.scopes.includes('computer') : false,
		masterdata: existing ? existing.scopes.includes('masterdata') : false,
		// A new key in a personal organisation starts without a window (specs/015).
		unlimited: existing ? existing.writeWindowDays === null : true,
		windowDays: existing?.writeWindowDays ?? 14
	}));
	let name = $state(start.name);
	let orgId = $state(start.orgId);
	let describe = $state(start.describe);
	let book = $state(start.book);
	let clock = $state(start.clock);
	let computer = $state(start.computer);
	let masterdata = $state(start.masterdata);
	let unlimited = $state(start.unlimited);
	let windowDays = $state(start.windowDays);
	let expiry = $state('90');
	let busy = $state(false);

	const org = $derived(organisations.find((o) => o.id === orgId));
	const ceiling = $derived(org?.ceiling ?? 90);
	const unlimitedOn = $derived(!!org?.unlimitedAllowed && unlimited);
	const orgLabel = (o: KeyOrganisation) =>
		o.kind === 'personal' ? i18n.t('userMenu.personalWorkspace') : o.name;
	const orgItems = $derived(
		organisations.map((o) => ({
			value: o.id,
			label: o.allowed ? orgLabel(o) : i18n.t('apiKeys.dialog.orgDisabled', { org: orgLabel(o) }),
			disabled: !o.allowed
		}))
	);
	const expiryItems = $derived([
		...EXPIRY.map((n) => ({ value: String(n), label: i18n.t('apiKeys.dialog.days', { n }) })),
		{ value: NEVER, label: i18n.t('apiKeys.dialog.never') }
	]);
	const valid = $derived(
		name.trim().length > 0 &&
			name.trim().length <= 60 &&
			!!org?.allowed &&
			(unlimitedOn || (Number.isInteger(windowDays) && windowDays >= 0 && windowDays <= ceiling))
	);

	function scopes(): ApiKeyScope[] {
		return [
			'read',
			...(describe ? (['describe'] as const) : []),
			...(book ? (['book'] as const) : []),
			...(clock ? (['clock'] as const) : []),
			...(computer ? (['computer'] as const) : []),
			...(masterdata && org?.masterdataAllowed ? (['masterdata'] as const) : [])
		];
	}

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		if (!valid) return;
		busy = true;
		const input = {
			name: name.trim(),
			scopes: scopes(),
			writeWindowDays: unlimitedOn ? null : windowDays
		};
		try {
			if (existing) {
				await updateApiKey(existing.id, input);
				toast.success(i18n.t('apiKeys.saved'));
				onSaved?.();
			} else {
				const expiresInDays = expiry === NEVER ? null : Number(expiry);
				const key = await createApiKey({ ...input, orgId, expiresInDays });
				onCreated?.({ key, name: input.name });
			}
		} catch (err) {
			toast.error(errorMessage(err, i18n.t('apiKeys.failed')));
		} finally {
			busy = false;
		}
	}
</script>

<AppDialog
	open={true}
	onOpenChange={(v) => {
		if (!v) onClose();
	}}
	title={i18n.t(
		!existing
			? 'apiKeys.dialog.createTitle'
			: existing.program === null
				? 'apiKeys.dialog.editTitle'
				: 'programs.editTitle'
	)}
	maxWidth="sm:max-w-lg"
	bodyClass="flex flex-col gap-4"
	footerClass="gap-3"
>
	<form id="api-key-form" class="key-form" data-testid="api-key-dialog" onsubmit={submit}>
		<div class="field">
			<Label for="api-key-name">{i18n.t('apiKeys.dialog.name')}</Label>
			<Input
				id="api-key-name"
				bind:value={name}
				maxlength={60}
				placeholder={i18n.t('apiKeys.dialog.namePlaceholder')}
				data-testid="api-key-name"
			/>
		</div>

		{#if !existing}
			<div class="field">
				<Label for="api-key-org">{i18n.t('apiKeys.dialog.org')}</Label>
				<Select.Root type="single" bind:value={orgId} items={orgItems}>
					<Select.Trigger id="api-key-org" data-testid="api-key-org">
						{org ? orgLabel(org) : ''}
					</Select.Trigger>
					<Select.Content>
						{#each orgItems as item (item.value)}
							<Select.Item value={item.value} label={item.label} disabled={item.disabled} />
						{/each}
					</Select.Content>
				</Select.Root>
			</div>
		{/if}

		<fieldset class="field">
			<legend class="field-label legend">{i18n.t('apiKeys.dialog.rights')}</legend>
			<label class="right">
				<Checkbox checked={true} disabled={true} />
				<span>
					<span class="right__name">{i18n.t('apiKeys.scope.read')}</span>
					<span class="right__hint">{i18n.t('apiKeys.scopeHint.read')}</span>
				</span>
			</label>
			<label class="right">
				<Checkbox bind:checked={describe} data-testid="api-key-scope-describe" />
				<span>
					<span class="right__name">{i18n.t('apiKeys.scope.describe')}</span>
					<span class="right__hint">{i18n.t('apiKeys.scopeHint.describe')}</span>
				</span>
			</label>
			<label class="right">
				<Checkbox bind:checked={book} data-testid="api-key-scope-book" />
				<span>
					<span class="right__name">{i18n.t('apiKeys.scope.book')}</span>
					<span class="right__hint">{i18n.t('apiKeys.scopeHint.book')}</span>
				</span>
			</label>
			<label class="right">
				<Checkbox bind:checked={clock} data-testid="api-key-scope-clock" />
				<span>
					<span class="right__name">{i18n.t('apiKeys.scope.clock')}</span>
					<span class="right__hint">{i18n.t('apiKeys.scopeHint.clock')}</span>
				</span>
			</label>
			<label class="right">
				<Checkbox bind:checked={computer} data-testid="api-key-scope-computer" />
				<span>
					<span class="right__name">{i18n.t('apiKeys.scope.computer')}</span>
					<span class="right__hint">{i18n.t('apiKeys.scopeHint.computer')}</span>
				</span>
			</label>
			{#if org?.masterdataAllowed}
				<label class="right">
					<Checkbox bind:checked={masterdata} data-testid="api-key-scope-masterdata" />
					<span>
						<span class="right__name">{i18n.t('apiKeys.scope.masterdata')}</span>
						<span class="right__hint">{i18n.t('apiKeys.scopeHint.masterdata')}</span>
					</span>
				</label>
			{/if}
		</fieldset>

		<div class="field">
			<Label for="api-key-window">{i18n.t('apiKeys.dialog.window')}</Label>
			{#if org?.unlimitedAllowed}
				<label class="right">
					<Checkbox bind:checked={unlimited} data-testid="api-key-unlimited" />
					<span>
						<span class="right__name">{i18n.t('apiKeys.dialog.unlimited')}</span>
						<span class="right__hint">{i18n.t('apiKeys.dialog.unlimitedHint')}</span>
					</span>
				</label>
			{/if}
			{#if !unlimitedOn}
				<Input
					id="api-key-window"
					type="number"
					min={0}
					max={ceiling}
					class="w-24"
					bind:value={windowDays}
					data-testid="api-key-window"
				/>
				<p class={['hint', { 'hint--error': windowDays > ceiling }]}>
					{i18n.t('apiKeys.dialog.windowHint', { max: ceiling })}
				</p>
			{/if}
		</div>

		{#if !existing}
			<div class="field">
				<Label for="api-key-expiry">{i18n.t('apiKeys.dialog.expiry')}</Label>
				<Select.Root type="single" bind:value={expiry} items={expiryItems}>
					<Select.Trigger id="api-key-expiry" class="w-[160px]" data-testid="api-key-expiry">
						{expiryItems.find((e) => e.value === expiry)?.label}
					</Select.Trigger>
					<Select.Content>
						{#each expiryItems as item (item.value)}
							<Select.Item value={item.value} label={item.label} />
						{/each}
					</Select.Content>
				</Select.Root>
				{#if expiry === NEVER}
					<p class="hint">{i18n.t('apiKeys.dialog.neverHint')}</p>
				{/if}
			</div>
		{/if}
	</form>
	{#snippet footer()}
		<Button variant="outline" disabled={busy} onclick={onClose}>{i18n.t('common.cancel')}</Button>
		<Button
			type="submit"
			form="api-key-form"
			disabled={busy || !valid}
			data-testid="api-key-submit"
		>
			{i18n.t(existing ? 'apiKeys.dialog.save' : 'apiKeys.dialog.create')}
		</Button>
	{/snippet}
</AppDialog>

<style>
	.key-form {
		display: flex;
		flex-direction: column;
		gap: 14px;
	}
	.field {
		display: flex;
		flex-direction: column;
		gap: 6px;
		border: 0;
		padding: 0;
		margin: 0;
	}
	.legend {
		margin-bottom: 4px;
	}
	/* Not a field label: `.field label` would set it in small capitals. */
	.right {
		display: flex;
		gap: 10px;
		align-items: flex-start;
		cursor: pointer;
		font-size: inherit;
		font-weight: inherit;
		letter-spacing: normal;
		text-transform: none;
		color: inherit;
	}
	.right__name {
		display: block;
		font-size: 14px;
		font-weight: 600;
		color: var(--ink);
	}
	.right__hint {
		display: block;
		font-size: 12px;
		color: var(--slate);
	}
	.hint {
		margin: 0;
		font-size: 12px;
		color: var(--slate);
	}
	.hint--error {
		color: var(--danger);
	}
</style>
