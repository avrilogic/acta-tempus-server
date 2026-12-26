<!-- A new password with a code from a mail (specs/023). -->
<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { requestPasswordCode, setPasswordByCode, signIn } from '#lib/calls/session.js';
	import AuthFrame from '#lib/components/auth/AuthFrame.svelte';
	import CodeField from '#lib/components/auth/CodeField.svelte';
	import NewPassword from '#lib/components/auth/NewPassword.svelte';
	import FormInput from '#lib/components/FormInput.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { createForm } from '#lib/form.js';
	import { signedInAs } from '#lib/frame.js';
	import { i18n } from '#lib/i18n/index.js';
	import { ForgottenSchema, PasswordByCodeSchema } from '#lib/schemas/auth.js';

	/** Where the code went; empty before. */
	let sentTo = $state('');

	const emailForm = createForm(
		ForgottenSchema,
		{ email: '' },
		async ({ email }) => {
			await requestPasswordCode(email);
			sentTo = email;
		},
		{ failed: 'email' }
	);
	const { form: address, enhance: sendsAddress, submitting: asking } = emailForm;

	const passwordForm = createForm(
		PasswordByCodeSchema,
		{ code: '', password: '' },
		async ({ code, password }) => {
			await setPasswordByCode({ email: sentTo, code, password });
			signedInAs(await signIn(sentTo, password));
			await goto(resolve('/(app)'));
		},
		{ failed: 'password' }
	);
	const { form, enhance, submitting } = passwordForm;
</script>

<svelte:head><title>{i18n.t('forgot.title')} – {i18n.t('app.name')}</title></svelte:head>

<AuthFrame headline={i18n.t('forgot.side')} lead={i18n.t('forgot.sideLead')}>
	{#snippet corner()}
		<a href={resolve('/(app)/login')}>{i18n.t('forgot.back')}</a>
	{/snippet}

	{#if sentTo}
		<form method="POST" {@attach enhance}>
			<h2>{i18n.t('forgot.newPassword')}</h2>
			<p class="note">{i18n.t('forgot.sent', { email: sentTo })}</p>
			<CodeField
				form={passwordForm}
				name="code"
				bind:value={$form.code}
				again={() => requestPasswordCode(sentTo)}
			/>
			<NewPassword
				form={passwordForm}
				name="password"
				label={i18n.t('forgot.newPassword')}
				bind:value={$form.password}
			/>
			<Button type="submit" class="submit" disabled={$submitting}>{i18n.t('forgot.save')}</Button>
			<p class="note">
				<button type="button" class="textlink" onclick={() => (sentTo = '')}>
					{i18n.t('forgot.otherAddress')}
				</button>
			</p>
		</form>
	{:else}
		<form method="POST" {@attach sendsAddress}>
			<h2>{i18n.t('forgot.title')}</h2>
			<p class="note">{i18n.t('forgot.hint')}</p>
			<FormInput
				fieldClass=""
				form={emailForm}
				name="email"
				type="email"
				label={i18n.t('auth.email')}
				bind:value={$address.email}
				autocomplete="email"
			/>
			<Button type="submit" class="submit" disabled={$asking}>{i18n.t('forgot.send')}</Button>
		</form>
	{/if}
</AuthFrame>
