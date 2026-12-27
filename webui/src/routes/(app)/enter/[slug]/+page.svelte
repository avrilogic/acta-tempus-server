<script lang="ts">
	import { invalidate } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import AuthCard from '#lib/components/auth/AuthCard.svelte';
	import LoginCard from '#lib/components/auth/LoginCard.svelte';
	import OrgMark from '#lib/components/auth/OrgMark.svelte';
	import ProviderButton from '#lib/components/auth/ProviderButton.svelte';
	import ProviderProblem from '#lib/components/auth/ProviderProblem.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { i18n } from '#lib/i18n/index.js';
	import { switchOrganization } from '#lib/org-switch.js';
	import { isPlatformOnly } from '#lib/permissions.js';
	import { safeRedirect } from '#lib/safe-redirect.js';
	import { signOutTo } from '#lib/sign-out.js';

	let { data } = $props();

	const here = $derived(data.memberships.find((m) => m.slug === page.params.slug?.toLowerCase()));
	const title = $derived(
		data.door ? i18n.t('enter.title', { org: data.door.name }) : i18n.t('auth.loginTitle')
	);
</script>

<svelte:head><title>{title} – {i18n.t('app.name')}</title></svelte:head>

{#if data.currentUser}
	<AuthCard title={data.door?.name ?? i18n.t('settings.org')}>
		{#if data.door}<div style="margin:0 0 16px"><OrgMark door={data.door} /></div>{/if}
		<ProviderProblem />
		<p data-testid="door-refusal">
			{#if data.closed && data.door?.provider}
				{i18n.t('enter.closed', { org: data.door.name, provider: data.door.provider })}
			{:else}
				{data.refusal ?? i18n.t('enter.notMember', { email: data.currentUser.email })}
			{/if}
		</p>
		<div class="actions">
			{#if data.door?.provider && !data.refusal}
				<ProviderButton
					label={data.door.provider}
					org={page.params.slug?.toLowerCase()}
					backTo={safeRedirect(page.url.searchParams.get('to')) ?? '/'}
					variant="default"
					class="w-full"
				/>
			{/if}
			{#if data.closed}
				{#each data.memberships.filter((m) => m.orgId !== here?.orgId) as other (other.orgId)}
					<Button
						variant="outline"
						class="w-full"
						onclick={() => switchOrganization(other.orgId)}
						data-testid="other-org"
					>
						{i18n.t('enter.goTo', {
							org: other.kind === 'personal' ? i18n.t('userMenu.personalWorkspace') : other.name
						})}
					</Button>
				{/each}
			{/if}
			{#if !data.closed}
				<Button
					href={isPlatformOnly(data.currentUser) ? resolve('/(app)/admin') : resolve('/(app)')}
					variant={data.door?.provider && !data.refusal ? 'outline' : 'default'}
					class="w-full"
				>
					{i18n.t('join.toApp')}
				</Button>
			{:else if data.currentUser.isSuperadmin}
				<Button href={resolve('/(app)/admin')} variant="outline" class="w-full">
					{i18n.t('enter.platform')}
				</Button>
			{/if}
			{#if !data.refusal}
				<Button
					variant="outline"
					class="w-full"
					onclick={() => signOutTo(location.pathname + location.search)}
				>
					{i18n.t('enter.otherAccount')}
				</Button>
			{/if}
		</div>
	</AuthCard>
{:else}
	<!-- The frame knows the person already: the load goes through the door now. -->
	<LoginCard door={data.door} status={data.status} done={() => invalidate('acta:frame')} />
{/if}
