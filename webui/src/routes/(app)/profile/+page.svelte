<script lang="ts">
	import { untrack } from 'svelte';
	import { changePassword, updateProfile } from '#lib/calls/accounts.js';
	import { updateWorktimeSettings } from '#lib/calls/worktime.js';
	import DeleteAccountCard from '#lib/components/DeleteAccountCard.svelte';
	import FormInput from '#lib/components/FormInput.svelte';
	import * as Form from '#lib/components/ui/form/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import * as Select from '#lib/components/ui/select/index.js';
	import WorkContractsPanel from '#lib/components/WorkContractsPanel.svelte';
	import LeaveBalanceCard from '#lib/components/leave/LeaveBalanceCard.svelte';
	import LeaveAccountDialog from '#lib/components/leave/LeaveAccountDialog.svelte';
	import HolidayRegionsPanel from '#lib/components/worktime/HolidayRegionsPanel.svelte';
	import RecordingSettingsCard from '#lib/components/worktime/RecordingSettingsCard.svelte';
	import LeaveSettingsCard from '#lib/components/leave/LeaveSettingsCard.svelte';
	import SpecialDaysPanel from '#lib/components/leave/SpecialDaysPanel.svelte';
	import MyAgentReports from '#lib/components/agent/MyAgentReports.svelte';
	import WaysCard from '#lib/components/WaysCard.svelte';
	import WorktimeFields from '#lib/components/WorktimeFields.svelte';
	import { createForm } from '#lib/form.js';
	import { i18n, APP_LOCALES } from '#lib/i18n/index.js';
	import { isSolo, rolesOf } from '#lib/permissions.js';
	import { refreshAll } from '#lib/refresh.svelte.js';
	import { ChangePasswordSchema, ProfileSchema } from '#lib/schemas/profile.js';
	import { WorktimeSettingsSchema } from '#lib/schemas/worktime.js';
	import { USER_PROFILE_COLORS } from '#lib/user-colors.js';

	let { data } = $props();

	const solo = $derived(isSolo(data.profile));
	const hasPassword = $derived(data.me?.hasPassword ?? true);
	/** The owner of a personal organisation keeps their own leave account (specs/010 US6). */
	let leaveAccountOpen = $state(false);

	const localeItems = $derived(
		APP_LOCALES.map((loc) => ({ value: loc, label: i18n.t(`common.locale.${loc}`) }))
	);

	// Every role of the account, e.g. "Org-Admin · Superadmin" (docu/feat/multi-role).
	const roleLabel = $derived(
		rolesOf(data.profile)
			.map((role) => i18n.t(`role.${role}` as const))
			.join(' · ')
	);

	// ── Own data ────────────────────────────────────────────────────────────
	let profileResult = $state<'saved' | { error: string } | null>(null);

	const profileForm = createForm(
		ProfileSchema,
		untrack(() => {
			const { firstName, lastName, jobTitle, initials, color, locale } = data.profile;
			return { firstName, lastName, jobTitle, initials, color, locale: locale ?? data.locale };
		}),
		async (values) => {
			profileResult = null;
			await updateProfile(values);
			await refreshAll();
			// Made from the names when left empty.
			values.initials = data.profile.initials;
		},
		{
			id: 'profile',
			failed: (error) => (profileResult = { error }),
			done: () => (profileResult = 'saved')
		}
	);
	const { form: profile, enhance: profileEnhance, submitting: profileSubmitting } = profileForm;

	const previewInitials = $derived($profile.initials.trim().toUpperCase() || data.profile.initials);

	// ── Password ────────────────────────────────────────────────────────────
	let passwordResult = $state<'saved' | { error: string } | null>(null);

	const passwordForm = createForm(
		ChangePasswordSchema,
		{
			hasPassword: untrack(() => hasPassword),
			currentPassword: '',
			newPassword: '',
			confirmPassword: ''
		},
		async ({ currentPassword, newPassword, confirmPassword }) => {
			passwordResult = null;
			await changePassword({ currentPassword, newPassword, confirmPassword });
			if (!hasPassword) await refreshAll();
		},
		{
			id: 'password',
			reset: true,
			failed: (error) => (passwordResult = { error }),
			done() {
				passwordResult = 'saved';
				passwordForm.reset({ data: { hasPassword: true } });
			}
		}
	);
	const { form: password, enhance: passwordEnhance, submitting: passwordSubmitting } = passwordForm;

	// ── Working days (solo only) ────────────────────────────────────────────
	let workdaysSaved = $state(false);

	const workdaysForm = createForm(
		WorktimeSettingsSchema,
		untrack(() => ({
			weeklyHoursTarget: data.organization?.weeklyHoursTarget ?? 40,
			workDays: data.organization?.workDays ?? [1, 2, 3, 4, 5]
		})),
		async (values) => {
			await updateWorktimeSettings(values);
			await refreshAll();
		},
		{
			id: 'workdays',
			done() {
				workdaysSaved = true;
				setTimeout(() => (workdaysSaved = false), 2000);
			}
		}
	);
	const {
		form: workdaysData,
		enhance: workdaysEnhance,
		submitting: workdaysSubmitting
	} = workdaysForm;
</script>

<div>
	<div class="settings-layout">
		<!-- Avatar & basics -->
		<div class="card">
			<div class="card__hd">
				<div>
					<h3 class="card__title">{i18n.t('profile.cardTitle')}</h3>
					<p class="card__sub">{i18n.t('profile.cardSub')}</p>
				</div>
			</div>

			<div class="profil-preview">
				<div class="avatar-box lg" style="background:{$profile.color}">{previewInitials}</div>
				<div>
					<div style="font-weight:700;font-size:18px">
						{data.profile.firstName}
						{data.profile.lastName}
					</div>
					<div style="color:var(--slate);font-size:13px;margin-top:2px">
						{data.profile.jobTitle || '—'}
					</div>
					<div style="color:var(--mute);font-size:12px;margin-top:4px">
						@{data.profile.username}
					</div>
				</div>
			</div>

			{#if profileResult === 'saved'}
				<div class="alert alert--success">{i18n.t('profile.saved')}</div>
			{:else if profileResult}
				<div class="alert alert--danger">{profileResult.error}</div>
			{/if}

			<form method="POST" class="form-stack" {@attach profileEnhance}>
				<div style="display:grid;grid-template-columns:1fr 1fr;gap:var(--s-4)">
					<FormInput
						form={profileForm}
						name="firstName"
						label={i18n.t('profile.firstName')}
						bind:value={$profile.firstName}
					/>
					<FormInput
						form={profileForm}
						name="lastName"
						label={i18n.t('profile.lastName')}
						bind:value={$profile.lastName}
					/>
				</div>

				<FormInput
					form={profileForm}
					name="jobTitle"
					label={i18n.t('profile.jobTitle')}
					bind:value={$profile.jobTitle}
					placeholder={i18n.t('profile.jobPlaceholder')}
				/>

				<Form.Field form={profileForm} name="locale" class="field space-y-0">
					<Select.Root type="single" bind:value={$profile.locale} items={localeItems}>
						<Form.Control id="locale">
							{#snippet children({ props })}
								<Form.Label>{i18n.t('profile.language')}</Form.Label>
								<Select.Trigger {...props} class="w-full">
									<Select.Value placeholder={i18n.t('profile.language')} />
								</Select.Trigger>
							{/snippet}
						</Form.Control>
						<Select.Content>
							{#each localeItems as loc (loc.value)}
								<Select.Item value={loc.value} label={loc.label} />
							{/each}
						</Select.Content>
					</Select.Root>
					<p class="field-hint">{i18n.t('profile.languageHint')}</p>
				</Form.Field>

				<FormInput
					form={profileForm}
					name="initials"
					label={i18n.t('profile.initials')}
					bind:value={$profile.initials}
					maxlength={3}
					placeholder={i18n.t('profile.initialsPlaceholder')}
				/>

				<!-- A stored colour outside the palette stays until another one is picked. -->
				<div class="field">
					<Label>{i18n.t('profile.color')}</Label>
					<div class="profil-colors" role="radiogroup" aria-label={i18n.t('profile.color')}>
						{#each USER_PROFILE_COLORS as c (c)}
							<label class="profil-colors__swatch" title={c}>
								<input type="radio" name="color" value={c} bind:group={$profile.color} />
								<span style="background:{c}" aria-hidden="true"></span>
							</label>
						{/each}
					</div>
				</div>

				<div class="form-actions">
					<Button type="submit" disabled={$profileSubmitting}>{i18n.t('profile.save')}</Button>
				</div>
			</form>
		</div>

		<!-- Konto (read-only) -->
		<div class="card">
			<div class="card__hd">
				<div>
					<h3 class="card__title">{i18n.t('profile.accountTitle')}</h3>
					<p class="card__sub">{i18n.t('profile.accountSub')}</p>
				</div>
			</div>
			<dl class="profil-dl">
				<div>
					<dt>{i18n.t('common.email')}</dt>
					<dd>{data.profile.email}</dd>
				</div>
				<div>
					<dt>{i18n.t('common.username')}</dt>
					<dd>@{data.profile.username}</dd>
				</div>
				<div>
					<dt>{i18n.t('common.role')}</dt>
					<dd>{roleLabel}</dd>
				</div>
				{#if data.organization}
					<div>
						<dt>{i18n.t('common.organization')}</dt>
						<dd>{data.organization.name}</dd>
					</div>
				{/if}
			</dl>
		</div>

		<!-- Password and other ways in -->
		{#if data.ways}
			<div class="card">
				<div class="card__hd">
					<div>
						<h3 class="card__title">{i18n.t('profile.passwordTitle')}</h3>
						<p class="card__sub">
							{hasPassword ? i18n.t('profile.passwordSub') : i18n.t('profile.passwordFirst')}
						</p>
					</div>
				</div>

				{#if passwordResult === 'saved'}
					<div class="alert alert--success">{i18n.t('profile.passwordChanged')}</div>
				{:else if passwordResult}
					<div class="alert alert--danger">{passwordResult.error}</div>
				{/if}

				<form method="POST" class="form-stack" {@attach passwordEnhance}>
					{#if hasPassword}
						<FormInput
							form={passwordForm}
							id="currentPassword"
							name="currentPassword"
							type="password"
							label={i18n.t('profile.passwordCurrent')}
							bind:value={$password.currentPassword}
							autocomplete="current-password"
						/>
					{/if}
					<FormInput
						form={passwordForm}
						id="newPassword"
						name="newPassword"
						type="password"
						label={i18n.t('profile.passwordNew')}
						bind:value={$password.newPassword}
						autocomplete="new-password"
					/>
					<FormInput
						form={passwordForm}
						id="confirmPassword"
						name="confirmPassword"
						type="password"
						label={i18n.t('profile.passwordConfirm')}
						bind:value={$password.confirmPassword}
						autocomplete="new-password"
					/>
					<div class="form-actions">
						<Button type="submit" disabled={$passwordSubmitting}>
							{i18n.t('profile.password')}
						</Button>
					</div>
				</form>
			</div>

			{#if data.ways.provider || data.ways.ways.length > 0}
				<WaysCard ways={data.ways} {hasPassword} />
			{/if}
		{:else}
			<div class="card" data-testid="only-this-org">
				<h3 class="card__title">{i18n.t('ways.title')}</h3>
				<p class="card__sub">
					{i18n.t('ways.onlyThisOrg', { org: data.organization?.name ?? '' })}
				</p>
			</div>
		{/if}

		<!-- Working days (solo only) -->
		{#if solo && data.organization}
			<div class="card">
				<div class="card__hd">
					<div>
						<h3 class="card__title">{i18n.t('profile.workdaysTitle')}</h3>
						<p class="card__sub">{i18n.t('profile.workdaysSub')}</p>
					</div>
				</div>

				<form method="POST" class="form-stack" {@attach workdaysEnhance}>
					<WorktimeFields
						form={workdaysForm}
						formData={workdaysData}
						weeklyId="profil-weekly-h"
						hideWeeklyHours={true}
					/>

					<div class="form-actions">
						<Button type="submit" disabled={$workdaysSubmitting}>
							{$workdaysSubmitting ? i18n.t('settings.worktime.saving') : i18n.t('common.save')}
						</Button>
						{#if workdaysSaved}
							<span style="font-size:12px;color:var(--success);font-weight:600">
								{i18n.t('common.savedCheck')}
							</span>
						{/if}
					</div>
				</form>
			</div>
		{/if}

		<!-- Work contracts -->
		{#if data.organization && data.contracts}
			<div class="card">
				<div class="card__hd">
					<div>
						<h3 class="card__title">{i18n.t('profile.contractsTitle')}</h3>
						<p class="card__sub">{i18n.t('profile.contractsSub')}</p>
					</div>
				</div>

				<div class="profil-contract-summary">
					{#if data.contracts.activeWeeklyHours === 0}
						<span class="profil-contract-summary__val" style="color:var(--danger)">
							{i18n.t('profile.exit')}
						</span>
					{:else if data.contracts.activeWeeklyHours != null}
						<span class="profil-contract-summary__val">
							{data.contracts.activeWeeklyHours}
							{i18n.t('contracts.hoursWeek')}
						</span>
						<span class="profil-contract-summary__hint">{i18n.t('profile.perContract')}</span>
					{:else}
						<span class="profil-contract-summary__val">—</span>
						<span class="profil-contract-summary__hint">{i18n.t('profile.noActiveContract')}</span>
					{/if}
				</div>

				<WorkContractsPanel
					contracts={data.contracts.contracts}
					orgDefaultHours={data.organization.weeklyHoursTarget}
					orgWorkDays={data.organization.workDays}
					defaultLeaveDays={data.organization.defaultLeaveDays}
					readOnly={!data.contracts.contractsEditable}
					personal={solo}
				/>
				<LeaveBalanceCard />
				{#if solo}
					<div class="leave-account-open">
						<Button
							variant="outline"
							size="sm"
							data-testid="leave-account-own"
							onclick={() => (leaveAccountOpen = true)}
						>
							{i18n.t('leave.account.edit')}
						</Button>
					</div>
				{/if}
			</div>
		{/if}
		{#if leaveAccountOpen}
			<LeaveAccountDialog
				userId={data.profile.id}
				name={`${data.profile.firstName} ${data.profile.lastName}`.trim()}
				onClose={() => (leaveAccountOpen = false)}
			/>
		{/if}

		<!-- Personal organisation: how working time is recorded (specs/012), public
		     holidays by region, special days and the carry-over deadline (specs/010) -->
		{#if solo && data.organization}
			<RecordingSettingsCard personal orgWorkDays={data.organization.workDays} />
			{#if data.holidayRegions}
				<HolidayRegionsPanel
					allRegions={data.holidayRegions.allRegions}
					subscribedRegionIds={data.holidayRegions.subscribedRegionIds}
					importedHolidays={data.holidayRegions.importedHolidays}
				/>
			{/if}
			<SpecialDaysPanel specialDays={data.specialDays} personal />
			<LeaveSettingsCard settings={data.organization} personal />
		{/if}

		<!-- What the person and their agents reported to the developers (specs/014 US4, US5) -->
		<MyAgentReports />

		<!-- Not in the session of a provider: it opens its organisation, not the account. -->
		{#if data.ways}
			<DeleteAccountCard {hasPassword} />
		{/if}
	</div>
</div>

<style>
	.leave-account-open {
		display: flex;
		justify-content: flex-end;
		margin-top: 8px;
	}

	.profil-preview {
		display: flex;
		align-items: center;
		gap: var(--s-5);
		margin-bottom: var(--s-5);
		padding-bottom: var(--s-5);
		border-bottom: 1px solid var(--line);
	}

	.profil-colors {
		display: flex;
		flex-wrap: wrap;
		gap: 10px;
		margin-top: 8px;
	}

	.profil-colors__swatch {
		cursor: pointer;
		position: relative;
	}

	.profil-colors__swatch input {
		position: absolute;
		opacity: 0;
		width: 0;
		height: 0;
	}

	.profil-colors__swatch span {
		display: block;
		width: 36px;
		height: 36px;
		border-radius: var(--r-2);
		border: 2px solid transparent;
		transition:
			border-color 100ms,
			transform 100ms;
	}

	.profil-colors__swatch input:checked + span,
	.profil-colors__swatch input:focus-visible + span {
		border-color: var(--ink);
		transform: scale(1.08);
	}

	.profil-dl {
		display: grid;
		gap: var(--s-4);
		margin: 0;
	}

	.profil-dl > div {
		display: grid;
		grid-template-columns: 140px 1fr;
		gap: var(--s-3);
		align-items: baseline;
	}

	.profil-dl dt {
		font-size: 12px;
		font-weight: 600;
		color: var(--slate);
		margin: 0;
	}

	.profil-dl dd {
		margin: 0;
		font-size: 14px;
		color: var(--ink);
	}

	.profil-contract-summary {
		display: flex;
		align-items: baseline;
		gap: 8px;
		flex-wrap: wrap;
	}

	.profil-contract-summary__val {
		font-family: var(--font-mono);
		font-size: 20px;
		font-weight: 700;
		color: var(--ink);
	}

	.profil-contract-summary__hint {
		font-size: 12px;
		color: var(--mute);
	}
</style>
