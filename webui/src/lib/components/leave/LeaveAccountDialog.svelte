<script lang="ts">
	import { toast } from 'svelte-sonner';
	import { resolve } from '$app/paths';
	import AppDialog from '#lib/components/AppDialog.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import * as Select from '#lib/components/ui/select/index.js';
	import { DateInput } from '#lib/components/datetime/index.js';
	import LeaveBalanceCard from './LeaveBalanceCard.svelte';
	import { errorMessage } from '#lib/api.js';
	import { addAdjustment, deleteAdjustment, leaveBalance, setLeaveYear } from '#lib/calls/leave.js';
	import { refreshAll } from '#lib/refresh.svelte.js';
	import { i18n } from '#lib/i18n/index.js';
	import { formatDayKey, formatDays } from '#lib/leave/format.js';
	import type { AdjustmentKind, YearBalance } from '#lib/leave/balance.js';

	/**
	 * The leave account of a person and year (specs/010 US6, T028): the
	 * entitlement set by hand, the carry-over and its deadline, the bookings —
	 * previous employers (§ 6), payout at an exit (§ 7 (4)), correction,
	 * forfeiture after the deadline — and the leave certificate. Admins for
	 * members, the owner of a personal organisation for themselves (FR-023).
	 */
	let {
		userId,
		name,
		onClose
	}: {
		/** The person whose account it is (also the own id). */
		userId: string;
		name: string;
		onClose: () => void;
	} = $props();

	let year = $state(new Date().getFullYear());
	let balance = $state<YearBalance | null>(null);
	let loadError = $state<string | null>(null);
	let busy = $state(false);
	let generation = $state(0);

	$effect(() => {
		const y = year;
		void generation;
		let live = true;
		leaveBalance(y, userId)
			.then((b) => {
				if (!live) return;
				balance = b;
				loadError = null;
				overrideText = b.override ? String(b.override.days) : '';
				overrideNote = b.override?.note ?? '';
				carryText = b.carryInManual ? String(b.carryIn) : '';
				deadline = b.carryUntil ?? '';
			})
			.catch((err) => {
				if (live) loadError = errorMessage(err, i18n.t('leave.toast.failed'));
			});
		return () => {
			live = false;
		};
	});

	const n = (v: number) => formatDays(v, i18n.locale);
	const d = (key: string) => formatDayKey(key, i18n.locale);
	const parse = (text: string) => {
		const v = Number(text.replace(',', '.'));
		return text.trim() === '' || Number.isNaN(v) ? null : v;
	};

	/** An exit inside the year: the rest can be paid out (§ 7 (4) BUrlG). */
	const exit = $derived.by(() => {
		if (!balance) return null;
		const last = balance.entitlement.employments[balance.entitlement.employments.length - 1];
		return last?.end && last.end.startsWith(String(year)) ? last.end : null;
	});

	async function run(action: () => Promise<unknown>, done: string) {
		busy = true;
		try {
			await action();
			generation++;
			await refreshAll();
			toast.success(done);
		} catch (err) {
			toast.error(errorMessage(err, i18n.t('leave.toast.failed')));
		} finally {
			busy = false;
		}
	}

	// ── Entitlement set by hand (FR-005) ────────────────────────────────────
	let overrideText = $state('');
	let overrideNote = $state('');
	const setOverride = (days: number | null) =>
		run(
			() =>
				setLeaveYear(userId, year, {
					overrideDays: days,
					overrideNote: days === null ? '' : overrideNote
				}),
			i18n.t('leave.account.saved')
		);

	// ── Carry-over and its deadline (FR-022) ────────────────────────────────
	let carryText = $state('');
	let deadline = $state('');
	const setCarry = (days: number | null) =>
		run(() => setLeaveYear(userId, year, { carryIn: days }), i18n.t('leave.account.saved'));
	const setDeadline = () =>
		run(
			() => setLeaveYear(userId, year, { carryoverUntil: deadline }),
			i18n.t('leave.account.saved')
		);

	// ── Bookings ────────────────────────────────────────────────────────────
	let kind = $state<AdjustmentKind>('correction');
	let daysText = $state('');
	let date = $state('');
	let note = $state('');

	const kinds = $derived.by(() => {
		void i18n.locale;
		return (['previous_employer', 'payout', 'correction', 'forfeiture'] as const).map((k) => ({
			value: k,
			label: i18n.t(`leave.adjustment.${k}`)
		}));
	});

	/** Payout and forfeiture take days away, § 6 is counted inside the entitlement. */
	function signed(k: AdjustmentKind, days: number) {
		if (k === 'payout' || k === 'forfeiture') return -Math.abs(days);
		if (k === 'previous_employer') return Math.abs(days);
		return days;
	}

	function book(k: AdjustmentKind, days: number, on: string | null, text: string) {
		return run(
			() =>
				addAdjustment(userId, year, {
					kind: k,
					days: signed(k, days),
					date: on || undefined,
					note: text
				}),
			i18n.t('leave.account.booked')
		);
	}

	async function addBooking() {
		const days = parse(daysText);
		if (days === null || days === 0) return;
		await book(kind, days, date, note);
		daysText = '';
		note = '';
		date = '';
	}

	const removeBooking = (id: string) =>
		run(() => deleteAdjustment(id), i18n.t('leave.account.removed'));

	/** What a booking does to the available days. */
	const onAvailable = (k: AdjustmentKind, days: number) =>
		k === 'previous_employer' ? -days : days;

	const certificateHref = $derived(
		`${resolve('/(app)/leave/certificate')}?year=${year}&user=${encodeURIComponent(userId)}`
	);
</script>

<AppDialog
	open={true}
	onOpenChange={(v) => {
		if (!v) onClose();
	}}
	title={i18n.t('leave.account.title', { name })}
	maxWidth="sm:max-w-2xl"
	bodyClass="flex flex-col gap-5"
>
	<div data-testid="leave-account" class="flex flex-col gap-5">
		<LeaveBalanceCard {userId} {year} plain onYearChange={(y) => (year = y)} />

		{#if loadError}
			<p class="msg msg--error">{loadError}</p>
		{/if}

		{#if balance}
			<section class="part">
				<h5>{i18n.t('leave.account.entitlement', { year })}</h5>
				<p class="hint">
					{i18n.t('leave.account.entitlementHint', { days: n(balance.entitlement.total) })}
				</p>
				<div class="row">
					<div class="field">
						<Label for="acc-override">{i18n.t('leave.account.overrideDays')}</Label>
						<Input
							id="acc-override"
							class="w-24 font-mono"
							inputmode="decimal"
							bind:value={overrideText}
						/>
					</div>
					<div class="field grow">
						<Label for="acc-override-note">{i18n.t('leave.account.overrideNote')}</Label>
						<Input
							id="acc-override-note"
							bind:value={overrideNote}
							placeholder={i18n.t('leave.account.overrideNotePlaceholder')}
						/>
					</div>
					<Button
						variant="outline"
						disabled={busy || parse(overrideText) === null}
						data-testid="acc-override-save"
						onclick={() => setOverride(parse(overrideText))}
					>
						{i18n.t('common.save')}
					</Button>
					{#if balance.override}
						<Button variant="ghost" disabled={busy} onclick={() => setOverride(null)}>
							{i18n.t('leave.account.useComputed')}
						</Button>
					{/if}
				</div>
			</section>

			<section class="part">
				<h5>{i18n.t('leave.account.carry', { year: year - 1 })}</h5>
				<p class="hint">
					{balance.carryInManual
						? i18n.t('leave.account.carryManual', { days: n(balance.carryIn) })
						: i18n.t('leave.account.carryComputed', { days: n(balance.carryIn) })}
				</p>
				<div class="row">
					<div class="field">
						<Label for="acc-carry">{i18n.t('leave.account.carryDays')}</Label>
						<Input
							id="acc-carry"
							class="w-24 font-mono"
							inputmode="decimal"
							bind:value={carryText}
						/>
					</div>
					<Button
						variant="outline"
						disabled={busy || parse(carryText) === null}
						onclick={() => setCarry(parse(carryText))}
					>
						{i18n.t('common.save')}
					</Button>
					{#if balance.carryInManual}
						<Button variant="ghost" disabled={busy} onclick={() => setCarry(null)}>
							{i18n.t('leave.account.useComputed')}
						</Button>
					{/if}
					<div class="field">
						<Label for="acc-deadline">{i18n.t('leave.account.deadline')}</Label>
						<DateInput id="acc-deadline" class="w-[170px]" bind:value={deadline} />
					</div>
					<Button
						variant="outline"
						disabled={busy}
						data-testid="acc-deadline-save"
						onclick={setDeadline}
					>
						{i18n.t('leave.account.deadlineSave')}
					</Button>
				</div>
				{#if balance.carryExpired}
					<div class="action" data-testid="acc-forfeit">
						<span>{i18n.t('leave.account.expired', { days: n(balance.carryLeft) })}</span>
						<Button
							size="sm"
							variant="outline"
							disabled={busy}
							onclick={() =>
								book(
									'forfeiture',
									balance!.carryLeft,
									balance!.carryUntil,
									i18n.t('leave.account.forfeitNote')
								)}
						>
							{i18n.t('leave.account.forfeit', { days: n(balance.carryLeft) })}
						</Button>
					</div>
				{/if}
			</section>

			<section class="part">
				<h5>{i18n.t('leave.account.bookings')}</h5>
				{#if exit && balance.available > 0}
					<div class="action" data-testid="acc-payout">
						<span>
							{i18n.t('leave.account.exit', { date: d(exit), days: n(balance.available) })}
						</span>
						<Button
							size="sm"
							disabled={busy}
							onclick={() =>
								book('payout', balance!.available, exit, i18n.t('leave.account.payoutNote'))}
						>
							{i18n.t('leave.account.payout', { days: n(balance.available) })}
						</Button>
					</div>
				{/if}
				{#if balance.adjustments.length === 0}
					<p class="hint">{i18n.t('leave.account.noBookings')}</p>
				{:else}
					<ul class="bookings">
						{#each balance.adjustments as a (a.id)}
							<li data-testid="acc-booking">
								<span class="bookings__kind">{i18n.t(`leave.adjustment.${a.kind}`)}</span>
								<span class={['bookings__days', { neg: onAvailable(a.kind, a.days) < 0 }]}>
									{onAvailable(a.kind, a.days) > 0 ? '+' : ''}{n(onAvailable(a.kind, a.days))}
								</span>
								<span class="bookings__note">
									{a.date ? d(a.date) : ''}{a.note ? ` · ${a.note}` : ''}
								</span>
								<button
									type="button"
									class="bookings__del"
									disabled={busy}
									aria-label={i18n.t('common.delete')}
									title={i18n.t('common.delete')}
									onclick={() => removeBooking(a.id)}
								>
									×
								</button>
							</li>
						{/each}
					</ul>
				{/if}
				<div class="row">
					<div class="field">
						<Label for="acc-kind">{i18n.t('leave.account.kind')}</Label>
						<Select.Root type="single" bind:value={kind} items={kinds}>
							<Select.Trigger id="acc-kind" class="w-[210px]">
								{kinds.find((k) => k.value === kind)?.label}
							</Select.Trigger>
							<Select.Content>
								{#each kinds as k (k.value)}
									<Select.Item value={k.value} label={k.label} />
								{/each}
							</Select.Content>
						</Select.Root>
					</div>
					<div class="field">
						<Label for="acc-days">{i18n.t('leave.account.days')}</Label>
						<Input id="acc-days" class="w-20 font-mono" inputmode="decimal" bind:value={daysText} />
					</div>
					<div class="field">
						<Label for="acc-date">{i18n.t('leave.account.date')}</Label>
						<DateInput id="acc-date" class="w-[170px]" bind:value={date} />
					</div>
					<div class="field grow">
						<Label for="acc-note">{i18n.t('leave.account.note')}</Label>
						<Input id="acc-note" bind:value={note} />
					</div>
					<Button
						variant="outline"
						disabled={busy || !parse(daysText)}
						data-testid="acc-book"
						onclick={addBooking}
					>
						{i18n.t('leave.account.book')}
					</Button>
				</div>
				<p class="hint">{i18n.t(`leave.account.kindHint.${kind}`)}</p>
			</section>
		{/if}
	</div>
	{#snippet footer()}
		<Button
			variant="ghost"
			class="mr-auto text-[var(--wine)]"
			data-testid="acc-certificate"
			data-href={certificateHref}
			onclick={() => window.open(certificateHref, '_blank', 'noopener')}
		>
			{i18n.t('leave.account.certificate')}
		</Button>
		<Button variant="outline" onclick={onClose}>{i18n.t('common.close')}</Button>
	{/snippet}
</AppDialog>

<style>
	.part {
		display: flex;
		flex-direction: column;
		gap: 8px;
		padding-top: 12px;
		border-top: 1px solid var(--line);
	}

	.part h5 {
		margin: 0;
		font-size: 13px;
		font-weight: 700;
		color: var(--ink);
	}

	.row {
		display: flex;
		flex-wrap: wrap;
		align-items: flex-end;
		gap: 10px;
	}

	.row .field {
		margin: 0;
	}

	.row .grow {
		flex: 1;
		min-width: 160px;
	}

	.hint {
		margin: 0;
		font-size: 12px;
		color: var(--slate);
	}

	.msg--error {
		margin: 0;
		color: var(--danger);
		font-size: 12px;
		font-weight: 600;
	}

	.action {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 8px;
		padding: 8px 12px;
		border-radius: var(--r-2);
		background: var(--paper);
		font-size: 12px;
		color: var(--ink);
	}

	.bookings {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 4px;
	}

	.bookings li {
		display: grid;
		grid-template-columns: 180px 64px minmax(0, 1fr) 24px;
		align-items: center;
		gap: 8px;
		padding: 4px 8px;
		border-radius: var(--r-2);
		background: var(--paper);
		font-size: 12px;
	}

	.bookings__kind {
		font-weight: 600;
		color: var(--ink);
	}

	.bookings__days {
		font-family: var(--font-mono);
		font-weight: 700;
		color: var(--success);
		text-align: right;
	}

	.bookings__days.neg {
		color: var(--danger);
	}

	.bookings__note {
		color: var(--slate);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.bookings__del {
		border: none;
		background: none;
		color: var(--mute);
		font-size: 16px;
		cursor: pointer;
	}

	.bookings__del:hover {
		color: var(--danger);
	}
</style>
