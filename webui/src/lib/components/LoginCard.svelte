<!-- The sign-in: the app's own page, and the door of an organisation with its
	name and logo (specs/020). -->
<script lang="ts">
	import { resolve } from '$app/paths';
	import { signIn, type Door } from '#lib/calls/session.js';
	import { createForm } from '#lib/form.js';
	import { signedInAs } from '#lib/frame.js';
	import type { CurrentUser } from '#lib/types.js';
	import { LoginSchema } from '#lib/schemas/auth.js';
	import * as Form from '#lib/components/ui/form/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { i18n } from '#lib/i18n/index.js';
	import OrgMark from './OrgMark.svelte';

	let { door = null, done }: { door?: Door | null; done: (user: CurrentUser) => Promise<unknown> } =
		$props();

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
</script>

<div class="login-wrap">
	<div class="login-card">
		<div class="brand">
			<span class="name">{i18n.t('app.name')}</span>
			<span class="sub">{i18n.t('app.tagline')}</span>
		</div>

		{#if door}
			<div class="door">
				<OrgMark {door} />
				<h2>{i18n.t('enter.title', { org: door.name })}</h2>
			</div>
		{:else}
			<h2>{i18n.t('auth.loginTitle')}</h2>
		{/if}

		<form method="POST" {@attach enhance}>
			<Form.Field form={loginForm} name="email">
				{#snippet children({ constraints })}
					<Form.Control>
						{#snippet children({ props })}
							<Form.Label>{i18n.t('auth.email')}</Form.Label>
							<Input
								{...props}
								type="email"
								bind:value={$form.email}
								autocomplete="username"
								placeholder="name@example.com"
								class="auth-input"
								{...constraints}
							/>
						{/snippet}
					</Form.Control>
					<Form.FieldErrors />
				{/snippet}
			</Form.Field>

			<Form.Field form={loginForm} name="password">
				{#snippet children({ constraints })}
					<Form.Control>
						{#snippet children({ props })}
							<Form.Label>{i18n.t('auth.password')}</Form.Label>
							<Input
								{...props}
								type="password"
								bind:value={$form.password}
								autocomplete="current-password"
								placeholder="••••••••"
								class="auth-input"
								{...constraints}
							/>
						{/snippet}
					</Form.Control>
					<Form.FieldErrors />
				{/snippet}
			</Form.Field>

			<Button type="submit" class="btn-login w-full" disabled={$submitting}>
				{#if $submitting}{i18n.t('auth.loggingIn')}{:else}{i18n.t('auth.login')}{/if}
			</Button>
		</form>

		<p class="footer-link">
			{#if door}
				{i18n.t('enter.noAccess')}
			{:else}
				{i18n.t('auth.noAccount')}
				<a href={resolve('/(app)/register')}>{i18n.t('auth.register')}</a>
			{/if}
		</p>
	</div>
</div>

<style>
	:global(body) {
		margin: 0;
		background: #0f0f14;
	}

	.login-wrap {
		min-height: 100dvh;
		display: flex;
		align-items: center;
		justify-content: center;
		background: #0f0f14;
	}

	.login-card {
		width: 100%;
		max-width: 380px;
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
		margin: 0 0 24px;
		letter-spacing: -0.02em;
		overflow-wrap: anywhere;
	}
	.door {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 16px;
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
