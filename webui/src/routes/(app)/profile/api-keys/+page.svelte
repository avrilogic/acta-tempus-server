<script lang="ts">
	import { resolve } from '$app/paths';
	import { refreshAll } from '#lib/refresh.svelte.js';
	import { toast } from 'svelte-sonner';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import ApiKeyCreated from '#lib/components/agent/ApiKeyCreated.svelte';
	import ApiKeyDialog from '#lib/components/agent/ApiKeyDialog.svelte';
	import ApiKeySetup from '#lib/components/agent/ApiKeySetup.svelte';
	import ProgramSetup from '#lib/components/agent/ProgramSetup.svelte';
	import { confirmDialog } from '#lib/confirm.svelte.js';
	import { errorMessage } from '#lib/api.js';
	import { revokeApiKey, type ApiKey } from '#lib/calls/agents.js';
	import { i18n, i18nFormat } from '#lib/i18n/index.js';
	import { can } from '#lib/store/user.js';

	/** Programs that signed in by themselves (specs/024), and the keys made by hand for
	 *  what cannot (specs/013 US1). */
	let { data } = $props();

	let dialog = $state<{ existing: ApiKey | null } | null>(null);
	let created = $state<{ key: string; name: string } | null>(null);
	let busy = $state<string | null>(null);

	/** What has been disconnected is of no more use to anybody. */
	const programs = $derived(data.keys.filter((k) => k.program !== null && k.state !== 'revoked'));
	const keys = $derived(data.keys.filter((k) => k.program === null));

	const canCreate = $derived(data.organisations.some((o) => o.allowed));
	/** The settings are those of the active organisation: only its admin finds the switch there. */
	const maySwitchOn = $derived(
		$can('settings:manage') &&
			data.organisations.some((o) => o.id === data.organization?.id && !o.allowed)
	);

	function orgName(key: ApiKey) {
		const org = data.organisations.find((o) => o.id === key.orgId);
		return org?.kind === 'personal' ? i18n.t('userMenu.personalWorkspace') : key.orgName;
	}

	function date(ms: number) {
		return i18nFormat.formatDate(new Date(ms), i18n.locale);
	}

	function ago(ms: number) {
		const minutes = Math.floor((Date.now() - ms) / 60_000);
		if (minutes < 1) return i18n.t('apiKeys.ago.now');
		if (minutes < 60) return i18n.t('apiKeys.ago.minutes', { n: minutes });
		const hours = Math.floor(minutes / 60);
		if (hours < 24) return i18n.t('apiKeys.ago.hours', { n: hours });
		return i18n.t('apiKeys.ago.days', { n: Math.floor(hours / 24) });
	}

	function stateLabel(key: ApiKey) {
		if (key.state === 'inactive' && key.inactiveReason) {
			return i18n.t(`apiKeys.inactive.${key.inactiveReason}`);
		}
		return i18n.t(`apiKeys.state.${key.state}`);
	}

	async function revoke(key: ApiKey) {
		const signedIn = key.program !== null;
		const ok = await confirmDialog({
			title: i18n.t(signedIn ? 'programs.disconnectConfirm' : 'apiKeys.revokeConfirm', {
				name: key.name
			}),
			description: i18n.t(signedIn ? 'programs.disconnectBody' : 'apiKeys.revokeConfirmBody'),
			confirmLabel: i18n.t(signedIn ? 'programs.disconnect' : 'apiKeys.revoke')
		});
		if (!ok) return;
		busy = key.id;
		try {
			await revokeApiKey(key.id);
			toast.success(i18n.t(signedIn ? 'programs.disconnected' : 'apiKeys.revoked'));
			await refreshAll();
		} catch (err) {
			toast.error(errorMessage(err, i18n.t('apiKeys.failed')));
		} finally {
			busy = null;
		}
	}
</script>

{#snippet list(items: ApiKey[])}
	<ul class="keys__list">
		{#each items as key (key.id)}
			<li
				class="keys__item"
				data-testid={key.program === null ? 'api-key' : 'program'}
				data-state={key.state}
			>
				<div class="keys__who">
					<div class="keys__name">
						{key.name}
						{#if key.program === null}
							<code class="keys__prefix">{key.prefix}…</code>
						{:else}
							<span class="keys__prefix">
								{key.program
									? i18n.t('programs.at', { host: key.program })
									: i18n.t('programs.here')}
							</span>
						{/if}
					</div>
					<div class="keys__meta">
						<span>{orgName(key)}</span>
						{#each key.scopes as scope (scope)}
							<Badge variant="secondary">{i18n.t(`apiKeys.scope.${scope}`)}</Badge>
						{/each}
						{#if key.scopes.includes('describe') || key.scopes.includes('book')}
							<span data-testid="api-key-window-label">
								{key.effectiveWindowDays === null
									? i18n.t('apiKeys.windowUnlimited')
									: key.effectiveWindowDays === 0
										? i18n.t('apiKeys.windowToday')
										: i18n.t('apiKeys.window', { days: key.effectiveWindowDays })}
							</span>
						{/if}
					</div>
					<div class="keys__meta">
						<span data-testid="api-key-end">
							{key.expiresAt === null
								? i18n.t('apiKeys.endless')
								: i18n.t(
										key.state === 'expired'
											? 'apiKeys.expired'
											: key.program === null
												? 'apiKeys.expires'
												: 'programs.unused',
										{ date: date(key.expiresAt) }
									)}
						</span>
						<span data-testid="api-key-used">
							{key.lastUsedAt
								? i18n.t('apiKeys.lastUsed', { when: ago(key.lastUsedAt) })
								: i18n.t('apiKeys.neverUsed')}
						</span>
					</div>
				</div>
				<Badge variant={key.state === 'active' ? 'default' : 'outline'} data-testid="api-key-state">
					{stateLabel(key)}
				</Badge>
				{#if key.state !== 'revoked'}
					<div class="keys__actions">
						<Button
							size="sm"
							variant="outline"
							disabled={busy !== null}
							data-testid="api-key-edit"
							onclick={() => (dialog = { existing: key })}
						>
							{i18n.t('apiKeys.edit')}
						</Button>
						<Button
							size="sm"
							variant="ghost"
							class="text-[var(--danger)]"
							disabled={busy !== null}
							data-testid="api-key-revoke"
							onclick={() => revoke(key)}
						>
							{i18n.t(key.program === null ? 'apiKeys.revoke' : 'programs.disconnect')}
						</Button>
					</div>
				{/if}
			</li>
		{/each}
	</ul>
{/snippet}

<div class="keys">
	{#if !data.mcpEnabled}
		<p class="keys__notice" data-testid="api-keys-platform-off">{i18n.t('apiKeys.platformOff')}</p>
	{/if}
	{#if !canCreate}
		<p class="keys__notice" data-testid="api-keys-none-allowed">
			{i18n.t('apiKeys.noOrgAllowed')}
			{#if maySwitchOn}
				<a href="{resolve('/(app)/settings')}#agent-access" class="keys__link">
					{i18n.t('apiKeys.switchOn')}
				</a>
			{:else}
				{i18n.t('apiKeys.askAdmin')}
			{/if}
		</p>
	{/if}

	<section class="card">
		<div class="card__hd">
			<div>
				<h3 class="card__title">{i18n.t('programs.title')}</h3>
				<p class="card__sub">{i18n.t('programs.intro')}</p>
			</div>
		</div>
		<div class="card__pad">
			<ProgramSetup />
		</div>
	</section>

	<section class="card">
		<div class="card__hd">
			<h3 class="card__title">{i18n.t('programs.connected')}</h3>
		</div>
		{#if programs.length === 0}
			<p class="keys__empty">{i18n.t('programs.none')}</p>
		{:else}
			{@render list(programs)}
		{/if}
	</section>

	<details class="card" data-testid="api-keys-by-hand">
		<summary class="keys__more">
			<span class="card__title">{i18n.t('apiKeys.title')}</span>
			<span class="card__sub">{i18n.t('apiKeys.intro')}</span>
		</summary>
		<div class="keys__new">
			<Button
				size="sm"
				disabled={!canCreate}
				data-testid="api-key-new"
				onclick={() => (dialog = { existing: null })}
			>
				{i18n.t('apiKeys.new')}
			</Button>
		</div>
		{#if keys.length === 0}
			<p class="keys__empty">{i18n.t('apiKeys.none')}</p>
		{:else}
			{@render list(keys)}
		{/if}
		<div class="card__pad">
			<h4 class="keys__how">{i18n.t('apiKeys.setup.title')}</h4>
			<ApiKeySetup />
		</div>
	</details>
</div>

{#if dialog}
	<ApiKeyDialog
		organisations={data.organisations}
		existing={dialog.existing}
		onClose={() => (dialog = null)}
		onCreated={(result) => {
			dialog = null;
			created = result;
			refreshAll();
		}}
		onSaved={() => {
			dialog = null;
			refreshAll();
		}}
	/>
{/if}

{#if created}
	<ApiKeyCreated {created} onClose={() => (created = null)} />
{/if}

<style>
	.keys {
		display: flex;
		flex-direction: column;
		gap: var(--s-5);
		max-width: 860px;
	}
	.keys__notice {
		margin: 0;
		padding: 10px 14px;
		border-radius: 8px;
		border: 1px solid var(--warning);
		background: color-mix(in srgb, var(--warning) 10%, transparent);
		font-size: 13px;
		color: var(--ink);
	}
	.keys__list {
		list-style: none;
		margin: 0;
		padding: var(--s-2) var(--s-4) var(--s-4);
		display: flex;
		flex-direction: column;
	}
	.keys__item {
		display: flex;
		align-items: center;
		gap: var(--s-3);
		padding: var(--s-3) 0;
		border-bottom: 1px solid var(--line);
		flex-wrap: wrap;
	}
	.keys__item:last-child {
		border-bottom: none;
	}
	.keys__item[data-state='revoked'],
	.keys__item[data-state='expired'] {
		opacity: 0.6;
	}
	.keys__who {
		flex: 1;
		min-width: 220px;
		display: flex;
		flex-direction: column;
		gap: 4px;
	}
	.keys__name {
		font-weight: 600;
		color: var(--ink);
		display: flex;
		gap: 8px;
		align-items: baseline;
		flex-wrap: wrap;
	}
	.keys__prefix {
		font-size: 12px;
		font-weight: 400;
		color: var(--slate);
	}
	.keys__meta {
		display: flex;
		gap: 6px;
		align-items: center;
		flex-wrap: wrap;
		font-size: 12px;
		color: var(--slate);
	}
	.keys__actions {
		display: flex;
		gap: 6px;
	}
	.keys__empty {
		padding: var(--s-4) var(--s-5);
		color: var(--slate);
		font-size: 13px;
		margin: 0;
	}
	.keys__more {
		padding: var(--s-4) var(--s-5);
		cursor: pointer;
	}
	.keys__more .card__title {
		display: inline;
	}
	.keys__more .card__sub {
		display: block;
	}
	.keys__new {
		padding: 0 var(--s-5);
	}
	.keys__how {
		margin: 0 0 var(--s-2);
		font-size: 14px;
		font-weight: 600;
		color: var(--ink);
	}
	.keys__link {
		color: var(--link);
		font-weight: 600;
	}
</style>
