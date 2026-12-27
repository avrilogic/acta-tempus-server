<!-- The sign-in: the app's own page, and the door of an organisation with its
	name and logo (specs/020). -->
<script lang="ts">
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { signIn, type Door } from '#lib/calls/session.js';
	import type { SignUpStatus } from '#lib/calls/sign-up.js';
	import FormInput from '#lib/components/FormInput.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { createForm } from '#lib/form.js';
	import { signedInAs } from '#lib/frame.js';
	import { i18n } from '#lib/i18n/index.js';
	import { safeRedirect } from '#lib/safe-redirect.js';
	import { LoginSchema } from '#lib/schemas/auth.js';
	import type { CurrentUser } from '#lib/types.js';
	import AuthFrame from './AuthFrame.svelte';
	import OrgFinder from './OrgFinder.svelte';
	import OrgMark from './OrgMark.svelte';
	import ProviderButton from './ProviderButton.svelte';
	import ProviderProblem from './ProviderProblem.svelte';

	let {
		door = null,
		status,
		done
	}: {
		door?: Door | null;
		status: SignUpStatus;
		done: (user: CurrentUser) => Promise<unknown>;
	} = $props();

	const loginForm = createForm(
		LoginSchema,
		{ email: '', password: '' },
		async ({ email, password }) => {
			const me = await signIn(email, password);
			signedInAs(me);
			await done(me.currentUser);
		},
		{ failed: 'password' }
	);

	const { form, enhance, submitting } = loginForm;

	const onward = $derived(
		safeRedirect(page.url.searchParams.get(door ? 'to' : 'redirectTo')) ?? '/'
	);
	const slug = $derived(page.params.slug?.toLowerCase());
	/** The provider of the installation leads to this door again. */
	const throughDoor = $derived(
		door ? `${page.url.pathname}?to=${encodeURIComponent(onward)}` : onward
	);
</script>

{#snippet mark()}
	{#if door}<OrgMark {door} />{/if}
{/snippet}
{#snippet finder()}
	<OrgFinder orgHosts={status.orgHosts} />
{/snippet}
{#snippet corner()}
	{i18n.t('auth.noAccount')}
	<a href={resolve('/(app)/register')}>{i18n.t('auth.signUpFree')}</a>
{/snippet}

<AuthFrame
	headline={door?.name ?? i18n.t('auth.side.back')}
	lead={door ? i18n.t('app.tagline') : ''}
	{mark}
	aside={door ? undefined : finder}
	corner={door || status.byInvitationOnly ? undefined : corner}
>
	<form method="POST" {@attach enhance}>
		{#if page.url.searchParams.has('deleted')}
			<div class="alert alert--success" role="status">{i18n.t('deleteAccount.done')}</div>
		{/if}
		<h2>{i18n.t('auth.loginTitle')}</h2>
		<ProviderProblem />
		{#if door?.provider}
			<ProviderButton
				label={door.provider}
				org={slug}
				backTo={onward}
				variant="default"
				class="submit"
			/>
		{/if}
		{#if door?.providerRequired}
			<p class="note">{i18n.t('enter.onlyProvider', { org: door.name })}</p>
			<p class="note"><a href={resolve('/(app)/login')}>{i18n.t('enter.elsewhere')}</a></p>
		{:else}
			{#if door?.provider}<p class="or">{i18n.t('auth.or')}</p>{/if}
			<FormInput
				fieldClass=""
				form={loginForm}
				name="email"
				type="email"
				label={i18n.t('auth.email')}
				bind:value={$form.email}
				autocomplete="username"
			/>
			<FormInput
				fieldClass=""
				form={loginForm}
				name="password"
				type="password"
				label={i18n.t('auth.password')}
				bind:value={$form.password}
				autocomplete="current-password"
			/>
			<Button
				type="submit"
				class="submit"
				variant={door?.provider ? 'outline' : 'default'}
				disabled={$submitting}
			>
				{$submitting ? i18n.t('auth.loggingIn') : i18n.t('auth.login')}
			</Button>
			{#if status.sendsMail}
				<p class="note">
					<a href={resolve('/(app)/forgot-password')}>{i18n.t('auth.forgot')}</a>
				</p>
			{/if}
			{#if status.provider && !door?.provider}
				<p class="or">{i18n.t('auth.or')}</p>
				<ProviderButton label={status.provider} backTo={throughDoor} />
			{/if}
		{/if}
		{#if door && !door.provider}<p class="note">{i18n.t('enter.noAccess')}</p>{/if}
	</form>
</AuthFrame>
