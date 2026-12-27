<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { untrack } from 'svelte';
	import { connect } from '#lib/calls/providers.js';
	import AuthFrame from '#lib/components/auth/AuthFrame.svelte';
	import FormInput from '#lib/components/FormInput.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { createForm } from '#lib/form.js';
	import { clearFrame } from '#lib/frame.js';
	import { i18n } from '#lib/i18n/index.js';
	import { safeRedirect } from '#lib/safe-redirect.js';
	import { ConnectSchema } from '#lib/schemas/auth.js';

	let { data } = $props();

	const arrival = $derived(data.arrival);
	/** Whoever is signed in here connects this account, unless they say otherwise. */
	const signedIn = untrack(() => (data.me && !data.me.onlyThisOrg ? data.me : null));
	let step = $state<'ask' | 'own' | 'other'>(signedIn ? 'own' : 'ask');

	const connectForm = createForm(
		ConnectSchema,
		{ own: signedIn !== null, needsPassword: true, email: '', password: '' },
		async ({ own, email, password }) => {
			const to = await connect(own ? '' : email, password);
			clearFrame();
			// eslint-disable-next-line svelte/no-navigation-without-resolve -- a path of this app
			await goto(safeRedirect(to) ?? resolve('/(app)'));
		},
		{ failed: 'password' }
	);
	const { form, enhance, submitting } = connectForm;

	function choose(next: 'own' | 'other') {
		step = next;
		$form.own = next === 'own';
		$form.needsPassword = next === 'other' || signedIn?.hasPassword !== false;
	}
	if (signedIn) choose('own');

	/** An invitation that led here goes along. */
	const invite = $derived(arrival?.backTo.match(/^\/join\/([\w-]+)/)?.[1]);
	const signUp = $derived(
		`${resolve('/(app)/register')}?arrived=1${invite ? `&invite=${invite}` : ''}`
	);
</script>

<svelte:head><title>{i18n.t('connect.title')} – {i18n.t('app.name')}</title></svelte:head>

{#if !arrival}
	<AuthFrame headline={i18n.t('connect.side')}>
		<div class="panel" data-testid="arrival-gone">
			<strong>{i18n.t('connect.goneTitle')}</strong>
			<p>{i18n.t('auth.problem.expired')}</p>
		</div>
		<p class="note again"><a href={resolve('/(app)/login')}>{i18n.t('forgot.back')}</a></p>
	</AuthFrame>
{:else}
	<AuthFrame
		headline={arrival.orgName
			? i18n.t('auth.side.invite', { org: arrival.orgName })
			: i18n.t('connect.side')}
		lead={arrival.email
			? i18n.t('connect.leadAs', { provider: arrival.provider, email: arrival.email })
			: i18n.t('connect.lead', { provider: arrival.provider })}
	>
		{#if step === 'ask'}
			<div class="choice">
				<h2>{i18n.t('connect.ask')}</h2>
				<p class="note">{i18n.t('connect.askHint')}</p>
				<Button class="submit" onclick={() => choose('other')}>{i18n.t('connect.yes')}</Button>
				<Button variant="outline" class="submit" href={signUp}>{i18n.t('connect.no')}</Button>
			</div>
		{:else}
			<form method="POST" {@attach enhance}>
				<h2>{i18n.t('connect.title')}</h2>
				{#if step === 'own' && signedIn}
					<div class="panel" data-testid="connect-as">
						<strong>{signedIn.currentUser.firstName} {signedIn.currentUser.lastName}</strong>
						<p>{signedIn.currentUser.email}</p>
					</div>
				{:else}
					<FormInput
						fieldClass=""
						form={connectForm}
						name="email"
						type="email"
						label={i18n.t('auth.email')}
						bind:value={$form.email}
						autocomplete="username"
					/>
				{/if}
				{#if $form.needsPassword}
					<FormInput
						fieldClass=""
						form={connectForm}
						name="password"
						type="password"
						label={i18n.t('auth.password')}
						bind:value={$form.password}
						autocomplete="current-password"
					/>
				{/if}
				<Button type="submit" class="submit" disabled={$submitting}>
					{i18n.t('connect.go')}
				</Button>
				<p class="note">
					{#if step === 'own'}
						<button type="button" class="textlink" onclick={() => choose('other')}>
							{i18n.t('connect.other')}
						</button>
						·
					{/if}
					<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved above -->
					<a href={signUp}>{i18n.t('connect.no')}</a>
				</p>
			</form>
		{/if}
	</AuthFrame>
{/if}

<style>
	.choice {
		display: flex;
		flex-direction: column;
		gap: 18px;
	}
	.again {
		margin-top: 16px;
	}
</style>
