<script lang="ts">
	import { invalidate } from '$app/navigation';
	import { resolve } from '$app/paths';
	import AuthCard from '#lib/components/AuthCard.svelte';
	import LoginCard from '#lib/components/LoginCard.svelte';
	import OrgMark from '#lib/components/OrgMark.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { i18n } from '#lib/i18n/index.js';
	import { isPlatformOnly } from '#lib/permissions.js';
	import { signOutTo } from '#lib/sign-out.js';

	let { data } = $props();

	const title = $derived(
		data.door ? i18n.t('enter.title', { org: data.door.name }) : i18n.t('auth.loginTitle')
	);
</script>

<svelte:head><title>{title} – {i18n.t('app.name')}</title></svelte:head>

{#if data.currentUser}
	<AuthCard title={data.door?.name ?? i18n.t('settings.org')}>
		{#if data.door}<div style="margin:0 0 16px"><OrgMark door={data.door} /></div>{/if}
		<p data-testid="door-refusal">
			{data.refusal ?? i18n.t('enter.notMember', { email: data.currentUser.email })}
		</p>
		<div class="actions">
			<Button
				href={isPlatformOnly(data.currentUser) ? resolve('/(app)/admin') : resolve('/(app)')}
				class="w-full"
			>
				{i18n.t('join.toApp')}
			</Button>
			{#if !data.refusal}
				<Button
					variant="outline"
					class="w-full border-white/20 bg-transparent text-white hover:bg-white/10"
					onclick={() => signOutTo(location.pathname + location.search)}
				>
					{i18n.t('enter.otherAccount')}
				</Button>
			{/if}
		</div>
	</AuthCard>
{:else}
	<!-- The frame knows the person already: the load goes through the door now. -->
	<LoginCard door={data.door} done={() => invalidate('acta:frame')} />
{/if}
