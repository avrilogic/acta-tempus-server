<script lang="ts">
	import type { PageData } from './$types';
	import { page } from '$app/state';
	import { toast } from 'svelte-sonner';
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import {
		ArrowUpRight01Icon,
		Copy01Icon,
		Link01Icon,
		Mail01Icon,
		UserAdd01Icon
	} from '@hugeicons/core-free-icons';
	import { errorText } from '#lib/api.js';
	import { setPreviousEmployer } from '#lib/calls/leave.js';
	import {
		createJoinLink,
		createMember,
		inviteMember,
		removeMember,
		resetPassword,
		revokeInvite,
		setMemberRole
	} from '#lib/calls/organization.js';
	import {
		contractDefaults,
		contractsOf,
		deleteContract,
		saveContract
	} from '#lib/calls/worktime.js';
	import AppDialog from '#lib/components/AppDialog.svelte';
	import ConfirmDialog from '#lib/components/ConfirmDialog.svelte';
	import FormInput from '#lib/components/FormInput.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import * as Form from '#lib/components/ui/form/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { DateInput } from '#lib/components/datetime/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import * as Select from '#lib/components/ui/select/index.js';
	import RecordingDialog from '#lib/components/worktime/RecordingDialog.svelte';
	import * as Tooltip from '#lib/components/ui/tooltip/index.js';
	import { createForm } from '#lib/form.js';
	import type { Role, WorkTimeContract } from '#lib/types.js';
	import { i18n } from '#lib/i18n/index.js';
	import ContractLeaveFields from '#lib/components/leave/ContractLeaveFields.svelte';
	import LeaveAccountDialog from '#lib/components/leave/LeaveAccountDialog.svelte';
	import PreviousEmployerField from '#lib/components/leave/PreviousEmployerField.svelte';
	import { startsEmploymentMidYear } from '#lib/leave/entitlement.js';
	import { refreshAll } from '#lib/refresh.svelte.js';
	import {
		AccountSchema,
		EMPTY_ACCOUNT,
		InviteSchema,
		JoinLinkSchema,
		ResetPasswordSchema,
		type TeamRole
	} from '#lib/schemas/members.js';
	import { localDateKey } from '#lib/utils.js';
	import { formatDays, formatWorkDays } from '#lib/leave/format.js';

	// Derived from the page data so the types follow the load.
	type MemberRow = PageData['members'][number];

	let { data } = $props();

	let showCreate = $state(false);
	let showInvite = $state(false);
	let showLink = $state(false);
	let resetPwUser = $state<MemberRow | null>(null);
	let removeConfirm = $state<MemberRow | null>(null);
	let revokeConfirm = $state<string | null>(null);
	/** The link to hand over after an invitation or a new join link. */
	let shareLink = $state<{ url: string; email: string | null } | null>(null);

	const roleItems = $derived.by(() => {
		void i18n.locale;
		return [
			{ value: 'member', label: i18n.t('role.member') },
			{ value: 'orgadmin', label: i18n.t('role.orgadmin') }
		];
	});
	const expiryItems = $derived.by(() => {
		void i18n.locale;
		return [
			{ value: '1', label: i18n.t('members.expiry.days', { n: 1 }) },
			{ value: '7', label: i18n.t('members.expiry.days', { n: 7 }) },
			{ value: '30', label: i18n.t('members.expiry.days', { n: 30 }) },
			{ value: '0', label: i18n.t('members.expiry.never') }
		];
	});
	const usesItems = $derived.by(() => {
		void i18n.locale;
		return [
			{ value: '0', label: i18n.t('members.uses.unlimited') },
			...[1, 5, 10, 25, 50].map((n) => ({
				value: String(n),
				label: i18n.t('members.uses.max', { n })
			}))
		];
	});
	const labelOf = (items: { value: string; label: string }[], v: string) =>
		items.find((i) => i.value === v)?.label ?? '';

	const joinUrl = (token: string) => `${page.url.origin}/join/${token}`;

	async function copy(url: string) {
		try {
			await navigator.clipboard.writeText(url);
			toast.success(i18n.t('members.copied'));
		} catch {
			toast.error(i18n.t('members.copyFailed'));
		}
	}

	/** Makes a change and loads the page again; a refusal is shown as a toast. */
	async function change(run: () => Promise<void>) {
		try {
			await run();
			await refreshAll();
		} catch (err) {
			toast.error(errorText(err));
		}
	}

	const inviteForm = createForm(
		InviteSchema,
		{ email: '', role: 'member' as TeamRole },
		async ({ email, role }) => {
			const invite = await inviteMember(email, role);
			await refreshAll();
			showInvite = false;
			shareLink = { url: joinUrl(invite.token), email: invite.email };
		},
		{ id: 'invite' }
	);
	const { form: invite, enhance: inviteEnhance, submitting: inviting } = inviteForm;

	const linkForm = createForm(
		JoinLinkSchema,
		{ label: '', role: 'member' as TeamRole, expiresInDays: 7, maxUses: 0 },
		async (link) => {
			const { token } = await createJoinLink(link);
			await refreshAll();
			showLink = false;
			shareLink = { url: joinUrl(token), email: null };
		},
		{ id: 'link' }
	);
	const { form: link, enhance: linkEnhance, submitting: linking } = linkForm;

	const accountForm = createForm(
		AccountSchema,
		EMPTY_ACCOUNT,
		async (account) => {
			await createMember(account);
			await refreshAll();
			showCreate = false;
			toast.success(i18n.t('members.accountCreated'));
		},
		{ id: 'account' }
	);
	const { form: account, enhance: accountEnhance, submitting: creating } = accountForm;

	const passwordForm = createForm(
		ResetPasswordSchema,
		{ password: '' },
		async ({ password }) => {
			if (!resetPwUser) return;
			await resetPassword(resetPwUser.id, password);
			resetPwUser = null;
			toast.success(i18n.t('members.passwordReset'));
		},
		{ id: 'password' }
	);
	const { form: newPassword, enhance: passwordEnhance, submitting: resetting } = passwordForm;

	function fmtDate(ms: number) {
		return i18n.formatDate(new Date(ms));
	}

	// ── Recording mode (specs/012 US4) ──────────────────────────────────────
	let recordingMember = $state<MemberRow | null>(null);

	// ── Leave account (specs/010 US6) ───────────────────────────────────────
	let leaveAccountMember = $state<MemberRow | null>(null);

	// ── Contracts ───────────────────────────────────────────────────────────
	let contractsUser = $state<MemberRow | null>(null);
	let contracts = $state<WorkTimeContract[]>([]);
	let contractsBusy = $state(false);
	let newContractDate = $state('');
	let newContractHours = $state<number>(40);
	let newContractNote = $state('');
	let newLeaveDays = $state<number | null>(null);
	let newWorkDays = $state<number[]>([1, 2, 3, 4, 5]);
	let addingContract = $state(false);
	/** § 6 BUrlG for a row that starts an employment inside a year (specs/010 D10). */
	let previousDays = $state<number | null>(null);
	const startsEmployment = $derived(
		/^\d{4}-\d{2}-\d{2}$/.test(newContractDate) &&
			startsEmploymentMidYear(
				contracts.map((c) => ({
					validFrom: localDateKey(new Date(c.validFrom)),
					weeklyHours: c.weeklyHoursTarget,
					employer: c.employer
				})),
				{ validFrom: newContractDate, weeklyHours: newContractHours, employer: '' }
			)
	);

	const orgWorkDays = $derived(data.organization.workDays);
	const sameDays = (a: number[], b: number[]) =>
		a.length === b.length && [...a].sort().every((d, i) => d === [...b].sort()[i]);

	/** A new row starts from the current one, else from the organisation (specs/010). */
	function resetLeaveFields(list: WorkTimeContract[]) {
		const active = activeContractFor(list);
		newLeaveDays = active ? active.leaveDaysPerYear : data.organization.defaultLeaveDays;
		newWorkDays = active?.workDays ?? [...orgWorkDays];
	}

	/** Valid today; the rows come by their first day. */
	const activeContractFor = (list: WorkTimeContract[]) =>
		list.findLast((c) => c.validFrom <= Date.now()) ?? null;

	function defaultHours(list: WorkTimeContract[]) {
		const active = activeContractFor(list);
		return active && active.weeklyHoursTarget > 0
			? active.weeklyHoursTarget
			: data.organization.weeklyHoursTarget;
	}

	async function openContracts(member: MemberRow) {
		contractsUser = member;
		contracts = [];
		contractsBusy = true;
		try {
			contracts = await contractsOf(member.id);
			newContractHours = defaultHours(contracts);
			resetLeaveFields(contracts);
			newContractDate = '';
			newContractNote = '';
		} catch (err) {
			toast.error(errorText(err));
		} finally {
			contractsBusy = false;
		}
	}

	async function saveNewContract() {
		if (!contractsUser || !newContractDate) return;
		addingContract = true;
		try {
			await saveContract({
				userId: contractsUser.id,
				validFrom: newContractDate,
				weeklyHoursTarget: newContractHours,
				note: newContractNote,
				leaveDaysPerYear: newLeaveDays,
				workDays: sameDays(newWorkDays, orgWorkDays) ? null : newWorkDays
			});
			if (startsEmployment) {
				await setPreviousEmployer(newContractDate, previousDays ?? 0, contractsUser.id);
			}
			contracts = await contractsOf(contractsUser.id);
			newContractDate = '';
			newContractNote = '';
			newContractHours = defaultHours(contracts);
			resetLeaveFields(contracts);
			await refreshAll();
		} catch (err) {
			toast.error(errorText(err));
		} finally {
			addingContract = false;
		}
	}

	const removeContract = (id: string) =>
		change(async () => {
			await deleteContract(id);
			contracts = contracts.filter((c) => c.id !== id);
		});

	/**
	 * A new row from a picked day starts from the model of the person on that
	 * day, else from their current row, else from the organisation (specs/012
	 * R12, FR-018). Every field stays editable.
	 */
	let defaultsRequest = 0;
	$effect(() => {
		const user = contractsUser;
		const validFrom = newContractDate;
		if (!user || !/^\d{4}-\d{2}-\d{2}$/.test(validFrom)) return;
		const mine = ++defaultsRequest;
		contractDefaults(validFrom, user.id)
			.then((d) => {
				// Only a model adds something; current row and organisation are set above.
				if (mine !== defaultsRequest || d.source !== 'model') return;
				newContractHours = d.weeklyHours;
				newLeaveDays = d.leaveDays;
				newWorkDays = d.workDays ?? [...orgWorkDays];
			})
			.catch(() => {}); // Then the row starts without the proposal.
	});

	const seats = $derived(data.seats);
	const freeSeats = $derived(seats.limit === null ? null : Math.max(0, seats.limit - seats.taken));
	/** Rows for free seats; many of them say nothing more. */
	const FREE_ROWS = 4;

	function openInvite() {
		inviteForm.reset();
		showInvite = true;
	}

	const orgDefault = $derived(data.organization.weeklyHoursTarget);
	const activeContractInDialog = $derived(activeContractFor(contracts));
</script>

<div class="settings-page">
	<div class="section-head">
		<div>
			<h2 class="section-head__title">{i18n.t('settings.users.title')}</h2>
			<p class="section-head__sub" data-testid="seats">
				{seats.limit === null
					? i18n.t('settings.users.subtitleCount', { n: data.members.length })
					: i18n.t('members.seats', { taken: seats.taken, limit: seats.limit })}
			</p>
		</div>
		<div class="section-head__actions">
			{#if data.seatsUrl}
				<Button variant="outline" href={data.seatsUrl} target="_blank" rel="noopener">
					{i18n.t('members.manageSeats')}
					<HugeiconsIcon icon={ArrowUpRight01Icon} size={15} />
				</Button>
			{/if}
			<Button disabled={freeSeats === 0} onclick={openInvite}>
				<HugeiconsIcon icon={Mail01Icon} size={15} />
				{i18n.t('members.invite')}
			</Button>
			<Button
				variant="outline"
				disabled={freeSeats === 0}
				onclick={() => {
					linkForm.reset();
					showLink = true;
				}}
			>
				<HugeiconsIcon icon={Link01Icon} size={15} />
				{i18n.t('members.newLink')}
			</Button>
			<Button
				variant="ghost"
				disabled={freeSeats === 0}
				onclick={() => {
					accountForm.reset();
					showCreate = true;
				}}
			>
				<HugeiconsIcon icon={UserAdd01Icon} size={15} />
				{i18n.t('members.createAccount')}
			</Button>
		</div>
	</div>

	{#if freeSeats === 0}
		<div class="alert full" data-testid="seats-full">{i18n.t('members.seatsFull')}</div>
	{/if}

	<div class="card scroll-x">
		<table class="table" style="min-width:680px">
			<thead>
				<tr>
					<th>{i18n.t('settings.users.col.name')}</th>
					<th>{i18n.t('settings.users.col.email')}</th>
					<th>{i18n.t('settings.users.col.role')}</th>
					<th>{i18n.t('settings.users.col.weeklyHours')}</th>
					<th>{i18n.t('recording.column')}</th>
					<th style="text-align:right">{i18n.t('common.actions')}</th>
				</tr>
			</thead>
			<tbody>
				{#each data.members as member (member.id)}
					<tr data-testid="member-{member.email}">
						<td>
							<div style="display:flex;align-items:center;gap:8px">
								<div class="avatar-box" style="background:{member.color}">
									{member.initials}
								</div>
								<div>
									<div style="font-weight:600">
										{member.firstName}
										{member.lastName}
										{#if member.id === data.currentUser?.id}
											<span class="you">{i18n.t('members.you')}</span>
										{/if}
									</div>
									<div style="font-size:11px;color:var(--slate)">@{member.username}</div>
								</div>
							</div>
						</td>
						<td style="color:var(--slate)">{member.email}</td>
						<td>
							<Select.Root
								type="single"
								items={roleItems}
								bind:value={
									() => member.role, (role) => change(() => setMemberRole(member.id, role as Role))
								}
							>
								<Select.Trigger size="sm" class="w-[130px]">
									{labelOf(roleItems, member.role)}
								</Select.Trigger>
								<Select.Content>
									{#each roleItems as role (role.value)}
										<Select.Item value={role.value} label={role.label} />
									{/each}
								</Select.Content>
							</Select.Root>
						</td>
						<td>
							<Button
								variant="ghost"
								size="sm"
								onclick={() => openContracts(member)}
								title={i18n.t('members.contractsHint')}
							>
								{#if member.worktime?.activeWeeklyHours === 0}
									<span style="font-weight:700;color:var(--danger)">
										{i18n.t('settings.users.exit')}
									</span>
								{:else if member.worktime?.activeWeeklyHours != null}
									<span class="font-mono font-bold">{member.worktime?.activeWeeklyHours}h</span>
									<span class="text-[10px] text-[var(--mute)]">
										{i18n.t('settings.users.contract')}
									</span>
								{:else}
									<span class="font-mono">{orgDefault}h</span>
									<span class="text-[10px] text-[var(--mute)]">
										{i18n.t('settings.users.noContract')}
									</span>
								{/if}
							</Button>
						</td>
						<td>
							<Button
								variant="ghost"
								size="sm"
								data-testid="recording-member"
								onclick={() => (recordingMember = member)}
							>
								{member.worktime?.recording.mode === 'clock'
									? i18n.t('recording.mode.clock')
									: i18n.t('recording.mode.entries')}
								{#if member.worktime?.recording.modelName}
									<span class="text-[10px] text-[var(--mute)]">
										{member.worktime.recording.modelName}
									</span>
								{/if}
							</Button>
						</td>
						<td style="text-align:right">
							<div style="display:flex;gap:6px;justify-content:flex-end">
								<Button
									variant="outline"
									size="sm"
									data-testid="leave-account-member"
									onclick={() => (leaveAccountMember = member)}
								>
									{i18n.t('leave.account.open')}
								</Button>
								{#if member.sharedAccount}
									<Tooltip.Provider>
										<Tooltip.Root>
											<Tooltip.Trigger>
												{#snippet child({ props })}
													<span {...props}>
														<Button variant="outline" size="sm" disabled>
															{i18n.t('settings.users.password')}
														</Button>
													</span>
												{/snippet}
											</Tooltip.Trigger>
											<Tooltip.Content>{i18n.t('members.sharedAccount')}</Tooltip.Content>
										</Tooltip.Root>
									</Tooltip.Provider>
								{:else}
									<Button
										variant="outline"
										size="sm"
										onclick={() => {
											passwordForm.reset();
											resetPwUser = member;
										}}
									>
										{i18n.t('settings.users.password')}
									</Button>
								{/if}
								{#if member.id !== data.currentUser?.id}
									<Button
										variant="outline"
										size="sm"
										class="text-[var(--danger)]"
										onclick={() => (removeConfirm = member)}
									>
										{i18n.t('settings.users.remove')}
									</Button>
								{/if}
							</div>
						</td>
					</tr>
				{/each}
				{#if freeSeats}
					{#each { length: Math.min(freeSeats, FREE_ROWS) }, i (i)}
						<tr class="free" data-testid="free-seat">
							<td colspan="6">
								<div class="free__row">
									<span class="free__mark"></span>
									<span>{i18n.t('members.seatFree')}</span>
									<Button size="sm" variant="ghost" onclick={openInvite}>
										{i18n.t('members.invite')}
									</Button>
								</div>
							</td>
						</tr>
					{/each}
					{#if freeSeats > FREE_ROWS}
						<tr>
							<td colspan="6" style="color:var(--slate)">
								{i18n.t('members.seatsMore', { n: freeSeats - FREE_ROWS })}
							</td>
						</tr>
					{/if}
				{/if}
			</tbody>
		</table>
	</div>

	<!-- INVITATIONS -->
	<section class="card block" data-testid="invites">
		<div class="card__hd">
			<div>
				<h3 class="card__title">{i18n.t('members.invitesTitle')}</h3>
				<p class="card__sub">{i18n.t('members.invitesSub')}</p>
			</div>
		</div>
		{#if data.invites.length === 0}
			<p class="empty">{i18n.t('members.invitesEmpty')}</p>
		{:else}
			<ul class="rows">
				{#each data.invites as invite (invite.id)}
					<li class="row" data-testid="invite-{invite.email}">
						<div class="row__main">
							<div class="row__title">{invite.email}</div>
							<div class="row__meta">
								<Badge variant="secondary">{i18n.t(`role.${invite.role}`)}</Badge>
								{#if invite.expiresAt}
									<span>{i18n.t('members.expires', { date: fmtDate(invite.expiresAt) })}</span>
								{/if}
							</div>
						</div>
						<div class="row__actions">
							<Button
								variant="ghost"
								size="sm"
								onclick={() => copy(joinUrl(invite.token))}
								title={i18n.t('members.copyLink')}
							>
								<HugeiconsIcon icon={Copy01Icon} size={14} />
								{i18n.t('members.copyLink')}
							</Button>
							<Button
								variant="ghost"
								size="sm"
								class="text-[var(--danger)]"
								onclick={() => (revokeConfirm = invite.id)}
							>
								{i18n.t('members.revoke')}
							</Button>
						</div>
					</li>
				{/each}
			</ul>
		{/if}
	</section>

	<!-- JOIN LINKS -->
	<section class="card block" data-testid="join-links">
		<div class="card__hd">
			<div>
				<h3 class="card__title">{i18n.t('members.linksTitle')}</h3>
				<p class="card__sub">{i18n.t('members.linksSub')}</p>
			</div>
		</div>
		{#if data.links.length === 0}
			<p class="empty">{i18n.t('members.linksEmpty')}</p>
		{:else}
			<ul class="rows">
				{#each data.links as link (link.id)}
					<li class="row" data-testid="join-link">
						<div class="row__main">
							<div class="row__title">
								{link.label || i18n.t('members.linkUnnamed')}
								<Badge variant={link.status === 'pending' ? 'secondary' : 'destructive'}>
									{i18n.t(`members.status.${link.status}`)}
								</Badge>
							</div>
							<div class="row__meta">
								<span>{i18n.t(`role.${link.role}`)}</span>
								<span>
									{link.maxUses
										? i18n.t('members.usesOf', { n: link.useCount, max: link.maxUses })
										: i18n.t('members.usesCount', { n: link.useCount })}
								</span>
								<span>
									{link.expiresAt
										? i18n.t('members.expires', { date: fmtDate(link.expiresAt) })
										: i18n.t('members.expiry.never')}
								</span>
							</div>
						</div>
						<div class="row__actions">
							{#if link.status === 'pending'}
								<Button variant="ghost" size="sm" onclick={() => copy(joinUrl(link.token))}>
									<HugeiconsIcon icon={Copy01Icon} size={14} />
									{i18n.t('members.copyLink')}
								</Button>
							{/if}
							<Button
								variant="ghost"
								size="sm"
								class="text-[var(--danger)]"
								onclick={() => (revokeConfirm = link.id)}
							>
								{i18n.t('members.revoke')}
							</Button>
						</div>
					</li>
				{/each}
			</ul>
		{/if}
	</section>
</div>

<!-- INVITE BY E-MAIL -->
<AppDialog
	bind:open={showInvite}
	title={i18n.t('members.invite')}
	maxWidth="sm:max-w-md"
	wrapBody={false}
>
	<form class="app-dialog__form" method="POST" {@attach inviteEnhance}>
		<div class="app-dialog__body">
			<p class="dialog-hint">{i18n.t('members.inviteHint')}</p>
			<FormInput
				form={inviteForm}
				name="email"
				type="email"
				label="{i18n.t('auth.email')} *"
				bind:value={$invite.email}
			/>
			<Form.Field form={inviteForm} name="role" class="field space-y-0">
				<Select.Root type="single" bind:value={$invite.role} items={roleItems}>
					<Form.Control>
						{#snippet children({ props })}
							<Form.Label>{i18n.t('common.role')}</Form.Label>
							<Select.Trigger {...props} class="w-full">
								{labelOf(roleItems, $invite.role)}
							</Select.Trigger>
						{/snippet}
					</Form.Control>
					<Select.Content>
						{#each roleItems as role (role.value)}
							<Select.Item value={role.value} label={role.label} />
						{/each}
					</Select.Content>
				</Select.Root>
			</Form.Field>
		</div>
		<div class="app-dialog__footer flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
			<Button type="button" variant="outline" onclick={() => (showInvite = false)}>
				{i18n.t('common.cancel')}
			</Button>
			<Button type="submit" disabled={$inviting}>{i18n.t('members.sendInvite')}</Button>
		</div>
	</form>
</AppDialog>

<!-- NEW JOIN LINK -->
<AppDialog
	bind:open={showLink}
	title={i18n.t('members.newLink')}
	maxWidth="sm:max-w-md"
	wrapBody={false}
>
	<form class="app-dialog__form" method="POST" {@attach linkEnhance}>
		<div class="app-dialog__body">
			<p class="dialog-hint">{i18n.t('members.linkHint')}</p>
			<FormInput
				form={linkForm}
				name="label"
				label={i18n.t('members.linkLabel')}
				bind:value={$link.label}
				maxlength={80}
				placeholder={i18n.t('members.linkLabelPlaceholder')}
			/>
			<Form.Field form={linkForm} name="role" class="field space-y-0">
				<Select.Root type="single" bind:value={$link.role} items={roleItems}>
					<Form.Control>
						{#snippet children({ props })}
							<Form.Label>{i18n.t('common.role')}</Form.Label>
							<Select.Trigger {...props} class="w-full">
								{labelOf(roleItems, $link.role)}
							</Select.Trigger>
						{/snippet}
					</Form.Control>
					<Select.Content>
						{#each roleItems as role (role.value)}
							<Select.Item value={role.value} label={role.label} />
						{/each}
					</Select.Content>
				</Select.Root>
			</Form.Field>
			<div style="display:grid;grid-template-columns:1fr 1fr;gap:var(--s-3)">
				<Form.Field form={linkForm} name="expiresInDays" class="field space-y-0">
					<Select.Root
						type="single"
						bind:value={() => String($link.expiresInDays), (n) => ($link.expiresInDays = Number(n))}
						items={expiryItems}
					>
						<Form.Control>
							{#snippet children({ props })}
								<Form.Label>{i18n.t('members.linkExpiry')}</Form.Label>
								<Select.Trigger {...props} class="w-full">
									{labelOf(expiryItems, String($link.expiresInDays))}
								</Select.Trigger>
							{/snippet}
						</Form.Control>
						<Select.Content>
							{#each expiryItems as item (item.value)}
								<Select.Item value={item.value} label={item.label} />
							{/each}
						</Select.Content>
					</Select.Root>
				</Form.Field>
				<Form.Field form={linkForm} name="maxUses" class="field space-y-0">
					<Select.Root
						type="single"
						bind:value={() => String($link.maxUses), (n) => ($link.maxUses = Number(n))}
						items={usesItems}
					>
						<Form.Control>
							{#snippet children({ props })}
								<Form.Label>{i18n.t('members.linkUses')}</Form.Label>
								<Select.Trigger {...props} class="w-full">
									{labelOf(usesItems, String($link.maxUses))}
								</Select.Trigger>
							{/snippet}
						</Form.Control>
						<Select.Content>
							{#each usesItems as item (item.value)}
								<Select.Item value={item.value} label={item.label} />
							{/each}
						</Select.Content>
					</Select.Root>
				</Form.Field>
			</div>
		</div>
		<div class="app-dialog__footer flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
			<Button type="button" variant="outline" onclick={() => (showLink = false)}>
				{i18n.t('common.cancel')}
			</Button>
			<Button type="submit" disabled={$linking}>{i18n.t('members.createLink')}</Button>
		</div>
	</form>
</AppDialog>

<!-- SHARE THE LINK -->
<AppDialog
	open={shareLink !== null}
	onOpenChange={(v) => {
		if (!v) shareLink = null;
	}}
	title={shareLink?.email ? i18n.t('members.invitedTitle') : i18n.t('members.linkReadyTitle')}
	maxWidth="sm:max-w-lg"
>
	<p class="dialog-hint">
		{shareLink?.email
			? i18n.t('members.invitedBody', { email: shareLink.email })
			: i18n.t('members.linkReadyBody')}
	</p>
	<div style="display:flex;gap:8px">
		<Input
			readonly
			value={shareLink?.url ?? ''}
			data-testid="share-link"
			onfocus={(e) => e.currentTarget.select()}
		/>
		<Button onclick={() => shareLink && copy(shareLink.url)}>
			<HugeiconsIcon icon={Copy01Icon} size={14} />
			{i18n.t('members.copy')}
		</Button>
	</div>
	{#snippet footer()}
		<Button variant="outline" onclick={() => (shareLink = null)}>{i18n.t('common.close')}</Button>
	{/snippet}
</AppDialog>

<!-- CREATE ACCOUNT -->
<AppDialog bind:open={showCreate} title={i18n.t('members.createAccount')} wrapBody={false}>
	<form class="app-dialog__form" method="POST" {@attach accountEnhance}>
		<div class="app-dialog__body">
			<p class="dialog-hint">{i18n.t('members.createHint')}</p>
			<div style="display:grid;grid-template-columns:1fr 1fr;gap:var(--s-4)">
				<FormInput
					form={accountForm}
					name="firstName"
					label="{i18n.t('auth.firstName')} *"
					bind:value={$account.firstName}
				/>
				<FormInput
					form={accountForm}
					name="lastName"
					label="{i18n.t('auth.lastName')} *"
					bind:value={$account.lastName}
				/>
			</div>
			<FormInput
				form={accountForm}
				name="email"
				type="email"
				label="{i18n.t('auth.email')} *"
				bind:value={$account.email}
			/>
			<FormInput
				form={accountForm}
				name="username"
				label="{i18n.t('common.username')} *"
				bind:value={$account.username}
			/>
			<FormInput
				form={accountForm}
				name="jobTitle"
				label={i18n.t('profile.jobTitle')}
				bind:value={$account.jobTitle}
			/>
			<FormInput
				form={accountForm}
				name="password"
				type="password"
				label="{i18n.t('settings.users.password')} * ({i18n.t('auth.passwordMinPlaceholder')})"
				bind:value={$account.password}
				autocomplete="new-password"
			/>
			<Form.Field form={accountForm} name="role" class="field space-y-0">
				<Select.Root type="single" bind:value={$account.role} items={roleItems}>
					<Form.Control>
						{#snippet children({ props })}
							<Form.Label>{i18n.t('common.role')}</Form.Label>
							<Select.Trigger {...props} class="w-full">
								{labelOf(roleItems, $account.role)}
							</Select.Trigger>
						{/snippet}
					</Form.Control>
					<Select.Content>
						{#each roleItems as role (role.value)}
							<Select.Item value={role.value} label={role.label} />
						{/each}
					</Select.Content>
				</Select.Root>
			</Form.Field>
		</div>
		<div class="app-dialog__footer flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
			<Button type="button" variant="outline" onclick={() => (showCreate = false)}>
				{i18n.t('common.cancel')}
			</Button>
			<Button type="submit" disabled={$creating}>{i18n.t('settings.users.inviteSubmit')}</Button>
		</div>
	</form>
</AppDialog>

<!-- RESET PASSWORD -->
<AppDialog
	open={resetPwUser !== null}
	onOpenChange={(v) => {
		if (!v) resetPwUser = null;
	}}
	title={i18n.t('settings.users.resetPassword.title')}
	maxWidth="sm:max-w-md"
	wrapBody={false}
>
	<form class="app-dialog__form" method="POST" {@attach passwordEnhance}>
		<div class="app-dialog__body">
			<p class="dialog-hint">
				{i18n.t('settings.users.resetPassword.forUser', {
					name: `${resetPwUser?.firstName ?? ''} ${resetPwUser?.lastName ?? ''}`.trim()
				})}
			</p>
			<FormInput
				form={passwordForm}
				name="password"
				type="password"
				label="{i18n.t('settings.users.resetPassword.newPassword')} *"
				bind:value={$newPassword.password}
				autocomplete="new-password"
			/>
		</div>
		<div class="app-dialog__footer flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
			<Button type="button" variant="outline" onclick={() => (resetPwUser = null)}>
				{i18n.t('common.cancel')}
			</Button>
			<Button type="submit" disabled={$resetting}>
				{i18n.t('settings.users.resetPassword.submit')}
			</Button>
		</div>
	</form>
</AppDialog>

<!-- CONTRACTS -->
<AppDialog
	open={contractsUser !== null}
	onOpenChange={(v) => {
		if (!v) contractsUser = null;
	}}
	title={contractsUser
		? i18n.t('settings.users.contractsTitle', {
				name: `${contractsUser.firstName} ${contractsUser.lastName}`
			})
		: ''}
	maxWidth="sm:max-w-2xl"
>
	<p class="dialog-hint">
		{i18n.t('members.contractsExplain')}
		{#if activeContractInDialog}
			{activeContractInDialog.weeklyHoursTarget === 0
				? i18n.t('members.contractsCurrentExit', {
						date: fmtDate(activeContractInDialog.validFrom)
					})
				: i18n.t('members.contractsCurrent', {
						hours: activeContractInDialog.weeklyHoursTarget,
						date: fmtDate(activeContractInDialog.validFrom)
					})}
		{:else}
			{i18n.t('members.contractsNone', { hours: orgDefault })}
		{/if}
	</p>

	{#if contractsBusy}
		<p class="dialog-hint">{i18n.t('common.loading')}</p>
	{:else if contracts.length === 0}
		<p class="dialog-hint">{i18n.t('settings.users.empty')}</p>
	{:else}
		<table class="contracts table">
			<thead>
				<tr>
					<th>{i18n.t('settings.users.contract.validFrom')}</th>
					<th style="text-align:right">{i18n.t('settings.users.contract.hoursPerWeek')}</th>
					<th style="text-align:right">{i18n.t('contracts.col.leaveDays')}</th>
					<th>{i18n.t('contracts.col.workDays')}</th>
					<th>{i18n.t('members.contractNote')}</th>
					<th></th>
				</tr>
			</thead>
			<tbody>
				{#each contracts as c (c.id)}
					<tr class={{ current: c.id === activeContractInDialog?.id }}>
						<td class="font-mono">
							{fmtDate(c.validFrom)}
							{#if c.id === activeContractInDialog?.id}
								<Badge variant="secondary">{i18n.t('settings.users.contract.current')}</Badge>
							{/if}
						</td>
						<td style="text-align:right" class="font-mono font-bold">
							{#if c.weeklyHoursTarget === 0}
								<span style="color:var(--danger)">{i18n.t('settings.users.exit')}</span>
							{:else}
								{c.weeklyHoursTarget}h
							{/if}
						</td>
						<td style="text-align:right" class="font-mono">
							{c.weeklyHoursTarget === 0 || c.leaveDaysPerYear === null
								? '—'
								: formatDays(c.leaveDaysPerYear, i18n.locale)}
						</td>
						<td style="color:var(--slate)">
							{c.workDays
								? formatWorkDays(c.workDays, i18n.locale)
								: i18n.t('contracts.workDaysOrg')}
						</td>
						<td style="color:var(--slate)">{c.note || '—'}</td>
						<td style="text-align:right">
							<Button
								variant="ghost"
								size="sm"
								class="text-[var(--danger)]"
								onclick={() => removeContract(c.id)}
							>
								{i18n.t('common.delete')}
							</Button>
						</td>
					</tr>
				{/each}
			</tbody>
		</table>
	{/if}

	<div class="new-contract">
		<p class="new-contract__title">{i18n.t('settings.users.contract.newEntry')}</p>
		<div class="new-contract__grid">
			<div class="field" style="margin:0">
				<Label for="nc-date">{i18n.t('settings.users.contract.validFrom')} *</Label>
				<DateInput id="nc-date" bind:value={newContractDate} required />
			</div>
			<div class="field" style="margin:0">
				<Label for="nc-hours">{i18n.t('settings.users.contract.hoursPerWeek')}</Label>
				<Input
					id="nc-hours"
					type="number"
					min="0"
					max="168"
					step="0.5"
					bind:value={newContractHours}
					class="font-mono"
				/>
			</div>
			<div class="field" style="margin:0">
				<Label for="nc-note">{i18n.t('members.contractNoteLabel')}</Label>
				<Input
					id="nc-note"
					bind:value={newContractNote}
					placeholder={i18n.t('members.contractNotePlaceholder')}
				/>
			</div>
		</div>
		{#if newContractHours > 0}
			<ContractLeaveFields
				bind:leaveDays={newLeaveDays}
				bind:workDays={newWorkDays}
				idPrefix="nc"
			/>
		{/if}
		{#if startsEmployment && contractsUser}
			<PreviousEmployerField
				validFrom={newContractDate}
				userId={contractsUser.id}
				onchange={(v) => (previousDays = v)}
				idPrefix="nc"
			/>
		{/if}
		<div style="margin-top:10px;display:flex;justify-content:flex-end">
			<Button onclick={saveNewContract} disabled={addingContract || !newContractDate}>
				{addingContract ? i18n.t('common.saving') : i18n.t('common.add')}
			</Button>
		</div>
	</div>
	{#snippet footer()}
		<Button variant="outline" onclick={() => (contractsUser = null)}>
			{i18n.t('common.close')}
		</Button>
	{/snippet}
</AppDialog>

<ConfirmDialog
	open={removeConfirm !== null}
	title={i18n.t('members.removeTitle', {
		name: `${removeConfirm?.firstName ?? ''} ${removeConfirm?.lastName ?? ''}`.trim()
	})}
	description={i18n.t('members.removeBody')}
	confirmLabel={i18n.t('settings.users.remove')}
	onConfirm={() => {
		const member = removeConfirm;
		return member && change(() => removeMember(member.id));
	}}
	onCancel={() => (removeConfirm = null)}
	onDone={() => (removeConfirm = null)}
/>

<ConfirmDialog
	open={revokeConfirm !== null}
	title={i18n.t('members.revokeTitle')}
	description={i18n.t('members.revokeBody')}
	confirmLabel={i18n.t('members.revoke')}
	onConfirm={() => {
		const id = revokeConfirm;
		return id && change(() => revokeInvite(id));
	}}
	onCancel={() => (revokeConfirm = null)}
	onDone={() => (revokeConfirm = null)}
/>

{#if leaveAccountMember}
	<LeaveAccountDialog
		userId={leaveAccountMember.id}
		name={`${leaveAccountMember.firstName} ${leaveAccountMember.lastName}`.trim()}
		onClose={() => (leaveAccountMember = null)}
	/>
{/if}

{#if recordingMember}
	<RecordingDialog
		member={recordingMember}
		hasContract={recordingMember.worktime?.hasContract ?? false}
		onClose={() => (recordingMember = null)}
	/>
{/if}

<style>
	.full {
		margin-bottom: var(--s-4);
		border-left: 3px solid var(--wine);
		background: var(--wine-tint);
	}
	.free__row {
		display: flex;
		align-items: center;
		gap: 8px;
		color: var(--slate);
	}
	.free__mark {
		width: 28px;
		height: 28px;
		border: 1px dashed var(--line-strong);
		border-radius: 50%;
	}
	.block {
		margin-top: var(--s-5);
	}
	.you {
		margin-left: 4px;
		font-size: 11px;
		font-weight: 500;
		color: var(--mute);
	}
	.empty {
		padding: var(--s-2) var(--s-5) var(--s-5);
		color: var(--slate);
		font-size: 13px;
		margin: 0;
	}
	.rows {
		list-style: none;
		margin: 0;
		padding: 0 var(--s-5) var(--s-3);
	}
	.row {
		display: flex;
		align-items: center;
		gap: var(--s-3);
		padding: var(--s-3) 0;
		border-bottom: 1px solid var(--line);
		flex-wrap: wrap;
	}
	.row:last-child {
		border-bottom: none;
	}
	.row__main {
		flex: 1;
		min-width: 200px;
	}
	.row__title {
		font-weight: 600;
		color: var(--ink);
		display: flex;
		align-items: center;
		gap: 8px;
	}
	.row__meta {
		display: flex;
		gap: 10px;
		align-items: center;
		margin-top: 3px;
		font-size: 12px;
		color: var(--slate);
		flex-wrap: wrap;
	}
	.row__actions {
		display: flex;
		gap: 4px;
	}
	.dialog-hint {
		font-size: 13px;
		color: var(--slate);
		margin: 0 0 var(--s-4);
	}
	.contracts {
		width: 100%;
		font-size: 13px;
		margin-bottom: 20px;
	}
	.contracts tr.current {
		background: var(--bg-sub);
	}
	.new-contract {
		border-top: 1px solid var(--line);
		padding-top: 16px;
	}
	.new-contract__title {
		font-size: 12px;
		font-weight: 600;
		color: var(--ink);
		margin: 0 0 10px;
	}
	.new-contract__grid {
		display: grid;
		grid-template-columns: 1fr 110px 1fr;
		gap: 10px;
		align-items: end;
	}
	@media (max-width: 560px) {
		.new-contract__grid {
			grid-template-columns: 1fr;
		}
	}
</style>
