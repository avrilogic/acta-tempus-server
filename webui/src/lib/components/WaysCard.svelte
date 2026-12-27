<!-- /profile: what else opens the account beside its password (specs/020). -->
<script lang="ts">
	import { toast } from 'svelte-sonner';
	import { errorText } from '#lib/api.js';
	import { disconnect, Wish, type Way, type Ways } from '#lib/calls/providers.js';
	import ProviderButton from '#lib/components/auth/ProviderButton.svelte';
	import ProviderProblem from '#lib/components/auth/ProviderProblem.svelte';
	import PasswordDialog from '#lib/components/PasswordDialog.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { i18n } from '#lib/i18n/index.js';
	import { refreshAll } from '#lib/refresh.svelte.js';

	let { ways, hasPassword }: { ways: Ways; hasPassword: boolean } = $props();

	let asking = $state<PasswordDialog>();
	const connected = $derived(ways.ways.some((w) => !w.orgName));

	async function end(way: Way) {
		const title = i18n.t('ways.disconnectTitle', { provider: way.provider });
		try {
			const went = await asking!.withPassword(title, (password) => disconnect(way.id, password));
			if (went) await refreshAll();
		} catch (err) {
			toast.error(errorText(err));
		}
	}
</script>

<PasswordDialog bind:this={asking} {hasPassword} />

<div class="card" data-testid="ways">
	<div class="card__hd">
		<div>
			<h3 class="card__title">{i18n.t('ways.title')}</h3>
			<p class="card__sub">{i18n.t('ways.sub')}</p>
		</div>
	</div>
	<ProviderProblem />
	{#each ways.ways as way (way.id)}
		<div class="way">
			<div>
				<div class="name">{way.provider}</div>
				<div class="opens">
					{way.orgName ? i18n.t('ways.opensOrg', { org: way.orgName }) : i18n.t('ways.opensAll')}
					· {i18n.t('ways.since', { date: i18n.formatDate(new Date(way.connectedAt)) })}
				</div>
			</div>
			<Button size="sm" variant="outline" onclick={() => end(way)}>
				{i18n.t('ways.disconnect')}
			</Button>
		</div>
	{/each}
	{#if ways.provider && !connected}
		<div class="form-actions">
			<ProviderButton
				label={ways.provider}
				wish={Wish.CONNECT}
				backTo="/profile"
				text={i18n.t('ways.connect', { provider: ways.provider })}
				class=""
			/>
		</div>
	{/if}
</div>

<style>
	.way {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--s-4);
		padding: 10px 0;
		border-bottom: 1px solid var(--line);
	}
	.way:last-child {
		border-bottom: 0;
	}
	.name {
		font-weight: 600;
		overflow-wrap: anywhere;
	}
	.opens {
		color: var(--slate);
		font-size: 13px;
	}
</style>
