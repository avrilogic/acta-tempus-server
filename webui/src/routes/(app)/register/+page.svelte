<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { untrack } from 'svelte';
	import { fieldErrors } from '#lib/api.js';
	import { Wish } from '#lib/calls/providers.js';
	import { signUp } from '#lib/calls/sign-up.js';
	import AuthFrame from '#lib/components/auth/AuthFrame.svelte';
	import CodeField from '#lib/components/auth/CodeField.svelte';
	import NewPassword from '#lib/components/auth/NewPassword.svelte';
	import ProviderButton from '#lib/components/auth/ProviderButton.svelte';
	import OrgNameFields from '#lib/components/auth/OrgNameFields.svelte';
	import WeekSheet from '#lib/components/auth/WeekSheet.svelte';
	import FormInput from '#lib/components/FormInput.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { createForm } from '#lib/form.js';
	import { clearFrame } from '#lib/frame.js';
	import { i18n } from '#lib/i18n/index.js';
	import { safeRedirect } from '#lib/safe-redirect.js';
	import { RegisterSchema } from '#lib/schemas/auth.js';

	let { data } = $props();

	const arrival = untrack(() => data.arrival);
	/** Their provider leads into this organisation. */
	const into = arrival?.orgName ?? '';

	/** The code is in the mail; the form waits for it with everything typed so far. */
	let codeStep = $state(false);
	/** A refusal that belongs to no field. */
	let failure = $state('');

	/** True: a code is on its way. */
	function send(code: string): Promise<boolean> {
		const { team, orgName, orgSlug, firstName, lastName, email, password } = $form;
		return signUp({
			firstName,
			lastName,
			email,
			password,
			code,
			arrived: arrival !== null,
			inviteToken: data.invite?.token,
			...(team ? { orgName, orgSlug } : {})
		});
	}

	const registerForm = createForm(
		RegisterSchema,
		{
			team: untrack(() => !data.invite && !into),
			orgName: '',
			orgSlug: '',
			firstName: arrival?.firstName ?? '',
			lastName: arrival?.lastName ?? '',
			email: untrack(() => data.invite?.email ?? arrival?.email ?? ''),
			arrived: arrival !== null,
			password: '',
			code: ''
		},
		async ({ code }) => {
			failure = '';
			try {
				if (await send(codeStep ? code : '')) {
					codeStep = true;
					return;
				}
			} catch (err) {
				// Somebody else took the address meanwhile: back to its field.
				const refused = Object.keys(fieldErrors(err));
				if (refused.length > 0 && !refused.includes('code')) codeStep = false;
				throw err;
			}
			// Signed in now; the frame leads a new owner to the setup.
			clearFrame();
			// The invitation is accepted already.
			const to = safeRedirect(arrival?.backTo);
			// eslint-disable-next-line svelte/no-navigation-without-resolve -- a path of this app
			await goto(to && !to.startsWith('/join/') ? to : resolve('/(app)'));
		},
		{ failed: (message) => (failure = message) }
	);
	const { form, enhance, submitting } = registerForm;

	const open = $derived(!data.closed && !data.inviteError);
	const seats = $derived(data.status.orgSeats);
	/** Numbers up to twelve as words. */
	const inWords = (n: number) => i18n.t('auth.numbers').split(' ')[n] ?? String(n);

	const side = $derived.by(() => {
		if (into) return { headline: i18n.t('auth.side.invite', { org: into }), lead: '' };
		if (data.invite)
			return { headline: i18n.t('auth.side.invite', { org: data.invite.orgName }), lead: '' };
		if (!$form.team || !open)
			return { headline: i18n.t('auth.side.solo'), lead: i18n.t('auth.side.soloLead') };
		if (seats < 3)
			return { headline: i18n.t('auth.side.team'), lead: i18n.t('auth.side.teamLead') };
		return {
			headline: i18n.t('auth.side.seats', { n: inWords(seats) }),
			lead: i18n.t('auth.side.seatsLead', { n: inWords(seats - 1).toLowerCase() })
		};
	});

	const sheet = $derived.by(() => {
		if (!$form.team) {
			const project = (n: number, ...days: string[]) => ({
				name: i18n.t(`auth.sheet.project${n}`),
				days
			});
			return {
				title: i18n.t('auth.sheet.week'),
				total: '30:30 h',
				rows: [
					project(1, '4:00', '5:30', '2:00', '6:15'),
					project(2, '3:45', '', '4:30', '2:00'),
					project(3, '', '2:30')
				]
			};
		}
		const me = $form.firstName.trim() || i18n.t('auth.sheet.you');
		const free = Math.min(4, seats > 0 ? seats - 1 : 4);
		return {
			title: $form.orgName.trim() || i18n.t('auth.sheet.team'),
			total: seats > 0 ? i18n.t('auth.sheet.seats', { n: seats }) : '30:30 h',
			rows: [
				{ name: me, days: ['7:45', '8:00', '6:30', '8:15'] },
				...Array.from({ length: free }, () => ({ name: i18n.t('auth.sheet.free') }))
			]
		};
	});

	const submitLabel = $derived(
		$form.team ? i18n.t('auth.createTeam') : i18n.t('auth.registerTitle')
	);
	const title = $derived(
		open && !data.invite && !arrival ? 'auth.signUpFree' : 'auth.registerTitle'
	);
</script>

<svelte:head><title>{i18n.t('auth.registerTitle')} – {i18n.t('app.name')}</title></svelte:head>

{#snippet week()}
	<WeekSheet {...sheet} />
{/snippet}
{#snippet circles()}
	<div class="circles" aria-hidden="true">
		<span>{i18n.t('auth.sheet.you')}</span>
		{#each sheet.rows.slice(1), i (i)}<span class="free"></span>{/each}
	</div>
{/snippet}

<AuthFrame
	{...side}
	aside={open && !data.invite && !into ? week : undefined}
	asideOnPhone={false}
	phone={$form.team && seats >= 3 && open ? circles : undefined}
>
	{#snippet corner()}
		{i18n.t('auth.hasAccount')}
		<a href={resolve('/(app)/login')}>{i18n.t('auth.login')}</a>
	{/snippet}

	{#if data.inviteError}
		<div class="panel" data-testid="invite-invalid">
			<strong>{i18n.t('join.title')}</strong>
			<p>{i18n.t(`join.error.${data.inviteError}`)}</p>
		</div>
	{:else if data.closed}
		<div class="panel" data-testid="registration-closed">
			<strong>{i18n.t('auth.registrationClosedTitle')}</strong>
			<p>{i18n.t('auth.registrationClosedBody')}</p>
		</div>
	{:else}
		<form method="POST" {@attach enhance}>
			{#if codeStep}
				<h2>{i18n.t('auth.code.title')}</h2>
				<p class="note">{i18n.t('auth.code.sent', { email: $form.email })}</p>
				<CodeField form={registerForm} name="code" bind:value={$form.code} again={() => send('')} />
			{:else}
				<h2>{i18n.t(title)}</h2>
				{#if arrival}
					<div class="panel" data-testid="arrival">
						{i18n.t(into ? 'connect.registerInto' : 'connect.register', {
							provider: arrival.provider,
							org: into
						})}
					</div>
				{/if}
				{#if data.invite}
					<div class="panel" data-testid="invite-banner">
						{i18n.t('join.registerBanner', {
							org: data.invite.orgName,
							role: i18n.t(`role.${data.invite.role}`)
						})}
					</div>
				{:else if !into}
					<div class="switch" role="group" aria-label={i18n.t('auth.forWhom')}>
						<button type="button" aria-pressed={$form.team} onclick={() => ($form.team = true)}>
							{i18n.t('auth.forTeam')}
						</button>
						<button type="button" aria-pressed={!$form.team} onclick={() => ($form.team = false)}>
							{i18n.t('auth.forMe')}
						</button>
					</div>
					{#if $form.team}
						<OrgNameFields
							form={registerForm}
							orgHosts={data.status.orgHosts}
							bind:name={$form.orgName}
							bind:slug={$form.orgSlug}
						/>
					{/if}
				{/if}
				<div class="pair">
					<FormInput
						fieldClass=""
						form={registerForm}
						name="firstName"
						label={i18n.t('auth.firstName')}
						bind:value={$form.firstName}
						autocomplete="given-name"
					/>
					<FormInput
						fieldClass=""
						form={registerForm}
						name="lastName"
						label={i18n.t('auth.lastName')}
						bind:value={$form.lastName}
						autocomplete="family-name"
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
					readonly={Boolean(data.invite?.email)}
				/>
				{#if !arrival}
					<NewPassword
						form={registerForm}
						name="password"
						label={i18n.t('auth.password')}
						bind:value={$form.password}
					/>
				{/if}
			{/if}

			{#if failure}<p class="failure" role="alert">{failure}</p>{/if}
			<Button
				type="submit"
				class="submit"
				disabled={$submitting || (codeStep && $form.code.replace(/\D/g, '').length < 8)}
			>
				{$submitting ? i18n.t('auth.creatingAccount') : submitLabel}
			</Button>
			{#if data.status.provider && !arrival && !codeStep}
				<p class="or">{i18n.t('auth.or')}</p>
				<ProviderButton
					label={data.status.provider}
					wish={Wish.SIGN_UP}
					backTo={data.invite ? `/join/${data.invite.token}` : '/'}
				/>
			{/if}
			{#if codeStep}
				<p class="note">
					<button type="button" class="textlink" onclick={() => (codeStep = false)}>
						{i18n.t('auth.code.back')}
					</button>
				</p>
			{/if}
		</form>
	{/if}
</AuthFrame>

<style>
	.switch {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 6px;
		padding: 5px;
		border-radius: 10px;
		background: #e6ecf2;
	}
	.switch button {
		height: 44px;
		border: 0;
		border-radius: 7px;
		background: none;
		color: var(--ink);
		font: inherit;
		font-weight: 600;
		cursor: pointer;
	}
	.switch button[aria-pressed='true'] {
		background: #fff;
		box-shadow: 0 1px 2px rgba(8, 25, 48, 0.12);
	}
	.circles {
		display: flex;
		gap: 8px;
	}
	.circles span {
		display: flex;
		align-items: center;
		justify-content: center;
		width: 40px;
		height: 40px;
		border-radius: 50%;
		background: #fff;
		color: #163f6e;
		font-size: 14px;
		font-weight: 700;
	}
	.circles .free {
		border: 2px dashed #9fbddc;
		background: none;
	}
</style>
