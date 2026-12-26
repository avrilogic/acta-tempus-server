<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { untrack } from 'svelte';
	import { signUp } from '#lib/calls/sign-up.js';
	import FormInput from '#lib/components/FormInput.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { createForm } from '#lib/form.js';
	import { clearFrame } from '#lib/frame.js';
	import { i18n } from '#lib/i18n/index.js';
	import { RegisterSchema } from '#lib/schemas/auth.js';

	let { data } = $props();

	const registerForm = createForm(
		RegisterSchema,
		{
			firstName: '',
			lastName: '',
			email: untrack(() => data.invite?.email ?? ''),
			password: '',
			passwordConfirm: ''
		},
		async ({ firstName, lastName, email, password }) => {
			const inviteToken = data.invite?.token;
			await signUp({ firstName, lastName, email, password, inviteToken });
			// Signed in now; the frame leads a new owner to the setup.
			clearFrame();
			await goto(resolve('/(app)'));
		},
		{ failed: 'email' }
	);

	const { form, enhance, submitting } = registerForm;
</script>

<svelte:head><title>{i18n.t('auth.registerTitle')} – {i18n.t('app.name')}</title></svelte:head>

<div class="login-wrap">
	<div class="login-card">
		<div class="brand">
			<span class="name">{i18n.t('app.name')}</span>
			<span class="sub">{i18n.t('app.tagline')}</span>
		</div>

		<h2>{i18n.t('auth.registerTitle')}</h2>
		{#if data.invite}
			<div class="invite-banner" data-testid="invite-banner">
				{i18n.t('join.registerBanner', {
					org: data.invite.orgName,
					role: i18n.t(`role.${data.invite.role}`)
				})}
			</div>
		{:else if !data.closed}
			<p class="hint">{i18n.t('auth.registerHint')}</p>
		{/if}

		{#if data.inviteError}
			<div class="invite-banner" data-testid="invite-invalid">
				<strong>{i18n.t('join.title')}</strong>
				<p>{i18n.t(`join.error.${data.inviteError}`)}</p>
			</div>
		{:else if data.closed}
			<div class="invite-banner" data-testid="registration-closed">
				<strong>{i18n.t('auth.registrationClosedTitle')}</strong>
				<p>{i18n.t('auth.registrationClosedBody')}</p>
			</div>
		{:else}
			<form method="POST" {@attach enhance}>
				<div class="field-row">
					<FormInput
						fieldClass=""
						form={registerForm}
						name="firstName"
						label={i18n.t('auth.firstName')}
						bind:value={$form.firstName}
						autocomplete="given-name"
						class="auth-input"
					/>
					<FormInput
						fieldClass=""
						form={registerForm}
						name="lastName"
						label={i18n.t('auth.lastName')}
						bind:value={$form.lastName}
						autocomplete="family-name"
						class="auth-input"
					/>
				</div>
				<FormInput
					fieldClass=""
					form={registerForm}
					name="email"
					type="email"
					label={i18n.t('auth.email')}
					bind:value={$form.email}
					autocomplete="email"
					placeholder="name@beispiel.de"
					class="auth-input"
					readonly={Boolean(data.invite?.email)}
				/>
				<FormInput
					fieldClass=""
					form={registerForm}
					name="password"
					type="password"
					label={i18n.t('auth.password')}
					bind:value={$form.password}
					autocomplete="new-password"
					placeholder={i18n.t('auth.passwordMinPlaceholder')}
					class="auth-input"
				/>
				<FormInput
					fieldClass=""
					form={registerForm}
					name="passwordConfirm"
					type="password"
					label={i18n.t('auth.passwordConfirm')}
					bind:value={$form.passwordConfirm}
					autocomplete="new-password"
					class="auth-input"
				/>

				<Button type="submit" class="btn-login w-full" disabled={$submitting}>
					{#if $submitting}{i18n.t('auth.creatingAccount')}{:else}{i18n.t(
							'auth.registerTitle'
						)}{/if}
				</Button>
			</form>
		{/if}

		<p class="footer-link">
			{i18n.t('auth.hasAccount')}
			<a href={resolve('/(app)/login')}>{i18n.t('auth.login')}</a>
		</p>
	</div>
</div>

<style>
	:global(body) {
		margin: 0;
		background: #0f0f14;
	}

	.invite-banner {
		margin: 0 0 18px;
		padding: 12px 14px;
		border-radius: 10px;
		background: rgba(255, 255, 255, 0.06);
		border: 1px solid rgba(255, 255, 255, 0.12);
		color: rgba(255, 255, 255, 0.85);
		font-size: 13px;
		line-height: 1.5;
	}

	.invite-banner p {
		margin: 4px 0 0;
	}

	.login-wrap {
		min-height: 100dvh;
		display: flex;
		align-items: center;
		justify-content: center;
		background: #0f0f14;
		padding: 24px 16px;
	}

	.login-card {
		width: 100%;
		max-width: 420px;
		background: #1a1a24;
		border: 1px solid rgba(255, 255, 255, 0.08);
		border-radius: 12px;
		padding: 40px 36px;
		box-shadow: 0 24px 64px rgba(0, 0, 0, 0.5);
	}

	.brand {
		display: flex;
		align-items: baseline;
		gap: 8px;
		margin-bottom: 32px;
	}
	.brand .name {
		font-size: 18px;
		font-weight: 700;
		color: #fff;
		letter-spacing: -0.02em;
	}
	.brand .sub {
		font-size: 12px;
		color: rgba(255, 255, 255, 0.35);
		text-transform: uppercase;
		letter-spacing: 0.08em;
	}

	h2 {
		font-size: 22px;
		font-weight: 700;
		color: #fff;
		margin: 0 0 8px;
		letter-spacing: -0.02em;
	}

	.hint {
		font-size: 13px;
		color: rgba(255, 255, 255, 0.45);
		margin: 0 0 24px;
		line-height: 1.5;
	}

	.field-row {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 12px;
	}

	:global(.login-card [data-slot='form-label']) {
		font-size: 12px;
		font-weight: 600;
		color: rgba(255, 255, 255, 0.5);
		text-transform: uppercase;
		letter-spacing: 0.06em;
	}

	:global(.login-card .auth-input) {
		height: 42px;
		background: rgba(255, 255, 255, 0.05);
		border-color: rgba(255, 255, 255, 0.1);
		color: #fff;
	}
	:global(.login-card .auth-input::placeholder) {
		color: rgba(255, 255, 255, 0.2);
	}

	:global(.login-card [data-slot='form-field-errors']) {
		color: #e88;
		font-size: 12px;
	}

	:global(.login-card .btn-login) {
		height: 44px;
		margin-top: 8px;
		background: #2b6cb0;
		color: #fff;
		border: none;
		font-size: 14px;
		font-weight: 600;
	}
	:global(.login-card .btn-login:hover:not(:disabled)) {
		background: #7a0a45;
	}

	.footer-link {
		margin: 20px 0 0;
		text-align: center;
		font-size: 13px;
		color: rgba(255, 255, 255, 0.45);
	}
	.footer-link a {
		color: #c98bb0;
		text-decoration: none;
	}
	.footer-link a:hover {
		text-decoration: underline;
	}
</style>
