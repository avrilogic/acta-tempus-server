<script lang="ts">
	import { resolve } from '$app/paths';
	import { untrack } from 'svelte';
	import { errorMessage } from '#lib/api.js';
	import { allowProgram, type KeyOrganisation } from '#lib/calls/agents.js';
	import AuthFrame from '#lib/components/auth/AuthFrame.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import * as Select from '#lib/components/ui/select/index.js';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { i18n } from '#lib/i18n/index.js';
	import { can } from '#lib/store/user.js';
	import type { ApiKeyScope } from '#lib/types.js';

	/** Yes or no to a program that wants to sign in (specs/024). */
	let { data } = $props();

	const program = $derived(data.program);
	const allowed = $derived(data.organisations.filter((o) => o.allowed));
	const orgLabel = (o: KeyOrganisation) =>
		o.kind === 'personal' ? i18n.t('userMenu.personalWorkspace') : o.name;
	const orgItems = $derived(allowed.map((o) => ({ value: o.id, label: orgLabel(o) })));

	let orgId = $state(
		untrack(() => (allowed.find((o) => o.id === data.organization?.id) ?? allowed[0])?.id ?? '')
	);
	let name = $state(untrack(() => program?.name ?? ''));
	const org = $derived(allowed.find((o) => o.id === orgId));

	const rights = $derived(
		(program?.scopes ?? []).filter((s) => s !== 'masterdata' || org?.masterdataAllowed)
	);
	let off = $state<Partial<Record<ApiKeyScope, boolean>>>(
		untrack(() =>
			Object.fromEntries((program?.scopes ?? []).map((s) => [s, !program?.suggested.includes(s)]))
		)
	);

	let step = $state<'ask' | 'busy' | 'allowed' | 'refused'>('ask');
	let failure = $state('');

	/** Out of the app: the server has looked at the address. */
	function leaveTo(url: string) {
		location.assign(url);
	}

	async function allow() {
		step = 'busy';
		failure = '';
		try {
			const scopes = rights.filter((s) => !off[s]);
			const to = await allowProgram(data.ask, { name: name.trim(), orgId, scopes });
			// A program on the own computer may open without this page going away.
			step = 'allowed';
			leaveTo(to);
		} catch (err) {
			failure = errorMessage(err, i18n.t('apiKeys.failed'));
			step = 'ask';
		}
	}

	function refuse() {
		step = 'refused';
		leaveTo(program?.refuseUrl ?? '/');
	}
</script>

<svelte:head><title>{i18n.t('allow.title')} – {i18n.t('app.name')}</title></svelte:head>

{#if !program}
	<AuthFrame headline={i18n.t('allow.title')}>
		<div class="panel" data-testid="allow-problem">
			<strong>{i18n.t('connect.goneTitle')}</strong>
			<p>{data.problem}</p>
		</div>
		<p class="note after"><a href={resolve('/(app)')}>{i18n.t('allow.toApp')}</a></p>
	</AuthFrame>
{:else}
	<AuthFrame
		headline={i18n.t('allow.headline', { program: program.name })}
		lead={i18n.t('allow.lead')}
	>
		{#if step === 'allowed' || step === 'refused'}
			<div class="panel" data-testid="allow-done">
				<strong>{i18n.t(step === 'allowed' ? 'allow.done' : 'allow.refused')}</strong>
				<p>{i18n.t('allow.back')}</p>
			</div>
			<p class="note after"><a href={resolve('/(app)')}>{i18n.t('allow.toApp')}</a></p>
		{:else}
			<div class="ask">
				<h2>{i18n.t('allow.title')}</h2>
				<div class="panel" data-testid="allow-program">
					<strong>{program.name}</strong>
					<p>
						{program.host
							? i18n.t('allow.leadsTo', { host: program.host })
							: i18n.t('allow.leadsHere')}
					</p>
				</div>
				{#if !org}
					<p class="note" data-testid="allow-no-org">
						{i18n.t('apiKeys.noOrgAllowed')}
						{#if $can('settings:manage')}
							<a href="{resolve('/(app)/settings')}#agent-access">{i18n.t('apiKeys.switchOn')}</a>
						{:else}
							{i18n.t('apiKeys.askAdmin')}
						{/if}
					</p>
				{:else}
					<div class="for">
						<Label for="allow-name">{i18n.t('allow.name')}</Label>
						<Input id="allow-name" bind:value={name} maxlength={60} data-testid="allow-name" />
						<p class="note">{i18n.t('allow.nameHint')}</p>
					</div>
					{#if allowed.length > 1}
						<div class="for">
							<Label for="allow-org">{i18n.t('allow.for')}</Label>
							<Select.Root type="single" bind:value={orgId} items={orgItems}>
								<Select.Trigger id="allow-org" data-testid="allow-org">
									{orgLabel(org)}
								</Select.Trigger>
								<Select.Content>
									{#each orgItems as item (item.value)}
										<Select.Item value={item.value} label={item.label} />
									{/each}
								</Select.Content>
							</Select.Root>
						</div>
					{/if}
					<div class="rights" role="group" aria-label={i18n.t('apiKeys.dialog.rights')}>
						{#each rights as right (right)}
							<label class="right">
								<span>
									<span class="right__name">{i18n.t(`allow.right.${right}`)}</span>
									<span class="right__hint">{i18n.t(`allow.hint.${right}`)}</span>
								</span>
								<Switch
									checked={right === 'read' || !off[right]}
									disabled={right === 'read'}
									onCheckedChange={(on) => (off[right] = !on)}
									data-testid="allow-{right}"
								/>
							</label>
						{/each}
					</div>
					{#if failure}<p class="failure" role="alert">{failure}</p>{/if}
					<Button
						class="submit"
						disabled={step === 'busy' || !name.trim()}
						onclick={allow}
						data-testid="allow-yes"
					>
						{i18n.t('allow.yes')}
					</Button>
				{/if}
				<Button
					variant="outline"
					class="submit"
					disabled={step === 'busy'}
					onclick={refuse}
					data-testid="allow-no"
				>
					{i18n.t('allow.no')}
				</Button>
				<p class="note">
					{i18n.t('allow.as', { email: data.currentUser?.email ?? '' })}
					{i18n.t('allow.later')}
				</p>
			</div>
		{/if}
	</AuthFrame>
{/if}

<style>
	.ask {
		display: flex;
		flex-direction: column;
		gap: 18px;
	}
	.for {
		display: flex;
		flex-direction: column;
		gap: 6px;
	}
	.rights {
		border: 1px solid #d5dfea;
		border-radius: 8px;
	}
	.right {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 16px;
		padding: 12px 16px;
		cursor: pointer;
	}
	.right + .right {
		border-top: 1px solid #d5dfea;
	}
	.right__name,
	.right__hint {
		display: block;
	}
	.right__hint {
		color: #46566a;
		font-size: 14px;
		font-weight: 400;
	}
	.after {
		margin-top: 16px;
	}
</style>
