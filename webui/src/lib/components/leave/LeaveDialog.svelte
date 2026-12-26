<script lang="ts">
	import { untrack } from 'svelte';
	import { toast } from 'svelte-sonner';
	import AppDialog from '#lib/components/AppDialog.svelte';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import { DateRangeInput } from '#lib/components/datetime/index.js';
	import { errorMessage } from '#lib/api.js';
	import { createLeave, previewLeave, updateLeave } from '#lib/calls/leave.js';
	import { refreshAll } from '#lib/refresh.svelte.js';
	import { i18n } from '#lib/i18n/index.js';
	import { formatDays, formatDayMonth } from '#lib/leave/format.js';
	import { isoWeekday } from '#lib/leave/dates.js';
	import { leaveDaysLabel, withdrawLeave } from '#lib/leave-actions.js';
	import type { LeaveDialogRequest } from '#lib/appstate.svelte.js';
	import type { LeavePreview, PreviewDay } from '#lib/leave/requests.js';

	/**
	 * Records leave or changes it (specs/010 US3, FR-008/FR-009): the period
	 * with half first and last day, each day with what it costs and why, the
	 * total, the balance afterwards, and warnings before anything is saved.
	 */
	let { request, onClose }: { request: LeaveDialogRequest; onClose: () => void } = $props();

	const editing = untrack(() => request.leave ?? null);
	let from = $state(untrack(() => request.from));
	let to = $state(untrack(() => request.to));
	let halfStart = $state(untrack(() => request.halfStart ?? false));
	let halfEnd = $state(untrack(() => request.halfEnd ?? false));
	let note = $state(untrack(() => request.leave?.note ?? ''));
	let saving = $state(false);

	let preview = $state<LeavePreview | null>(null);
	let previewError = $state<string | null>(null);
	let loading = $state(false);
	let seq = 0;

	const valid = $derived(
		/^\d{4}-\d{2}-\d{2}$/.test(from) && /^\d{4}-\d{2}-\d{2}$/.test(to) && to >= from
	);

	// The preview follows every change of the period, the last answer wins.
	$effect(() => {
		const input = { from, to, halfStart, halfEnd };
		if (!valid) {
			preview = null;
			return;
		}
		const mine = ++seq;
		loading = true;
		const timer = setTimeout(async () => {
			try {
				const result = await previewLeave(input, editing?.id);
				if (mine !== seq) return;
				preview = result;
				previewError = null;
			} catch (err) {
				if (mine !== seq) return;
				preview = null;
				previewError = errorMessage(err, i18n.t('leave.toast.failed'));
			} finally {
				if (mine === seq) loading = false;
			}
		}, 120);
		return () => clearTimeout(timer);
	});

	const shortfalls = $derived(
		(preview?.years ?? []).filter((y) => y.hasAccount && y.availableAfter < 0)
	);
	const blocked = $derived(
		!preview || preview.total <= 0 || preview.overlaps.length > 0 || preview.pastLocked
	);
	const hasSick = $derived((preview?.days ?? []).some((d) => d.reason === 'sick'));

	const n = (v: number) => formatDays(v, i18n.locale);
	const dm = (key: string) => formatDayMonth(key, i18n.locale);

	function weekday(key: string) {
		void i18n.locale;
		const names = i18n.weekdayShortNames();
		return names[isoWeekday(key) % 7];
	}

	function costText(day: PreviewDay) {
		if (day.cost === 0) return '–';
		return day.cost === 1 ? '1' : '½';
	}

	function reasonText(day: PreviewDay) {
		void i18n.locale;
		const source = (s: 'imported' | 'organization' | 'person') =>
			s === 'imported' ? '' : ` (${i18n.t(`leave.reason.source.${s}`)})`;
		const parts: string[] = [];
		switch (day.reason) {
			case 'leave':
				if (day.holiday?.half) {
					parts.push(i18n.t('leave.reason.halfHoliday') + source(day.holiday.source));
				} else if (day.closure?.half) {
					parts.push(i18n.t('leave.reason.halfClosure'));
				} else if (day.halfLeave) {
					parts.push(i18n.t('leave.reason.halfLeave'));
				}
				break;
			case 'nonWorkDay':
				parts.push(
					isoWeekday(day.key) >= 6
						? i18n.t('leave.reason.weekend')
						: i18n.t('leave.reason.nonWorkDay')
				);
				break;
			case 'notEmployed':
				parts.push(i18n.t('leave.reason.notEmployed'));
				break;
			case 'holiday':
				parts.push(
					day.holiday?.name
						? `${i18n.t('leave.reason.holiday')}: ${day.holiday.name}`
						: i18n.t('leave.reason.holiday')
				);
				break;
			case 'sick':
				parts.push(i18n.t('leave.reason.sick'));
				break;
			case 'other':
				parts.push(i18n.t('leave.reason.other'));
				break;
			case 'closure':
				parts.push(day.closure?.note || i18n.t('leave.reason.closure'));
				break;
			case 'overlap':
				parts.push(i18n.t('leave.reason.overlap'));
				break;
		}
		return parts.join(' · ');
	}

	async function submit() {
		if (blocked || saving) return;
		saving = true;
		try {
			const range = { from, to, halfStart, halfEnd, note };
			if (editing) {
				await updateLeave(editing, range);
				toast.success(i18n.t('leave.toast.updated'));
			} else {
				const created = await createLeave(range);
				const days = leaveDaysLabel(preview!.total);
				toast.success(
					i18n.t(
						created.status === 'requested' ? 'leave.toast.requested' : 'leave.toast.recorded',
						{ days }
					)
				);
			}
			await refreshAll();
			onClose();
		} catch (err) {
			toast.error(errorMessage(err, i18n.t('leave.toast.failed')));
		} finally {
			saving = false;
		}
	}

	async function withdraw() {
		if (!editing) return;
		onClose();
		await withdrawLeave(editing);
	}
</script>

<AppDialog
	open={true}
	onOpenChange={(v) => {
		if (!v) onClose();
	}}
	maxWidth="sm:max-w-lg"
	bodyClass="flex flex-col gap-4"
	footerClass="gap-3"
>
	{#snippet header()}
		<Dialog.Title class="text-base font-bold text-[var(--ink)]">
			{editing ? i18n.t('leave.dialog.titleEdit') : i18n.t('leave.dialog.title')}
		</Dialog.Title>
	{/snippet}
	<div data-testid="leave-dialog" class="flex flex-col gap-4">
		<DateRangeInput
			bind:from
			bind:to
			bind:halfStart
			bind:halfEnd
			halfDays
			fromId="leave-from"
			toId="leave-to"
		>
			{#snippet summary()}
				<p class="leave-dialog__total" aria-live="polite" data-testid="leave-total">
					{#if preview}
						<strong>{leaveDaysLabel(preview.total)}</strong>
						{#each preview.years.filter((y) => y.hasAccount) as y (y.year)}
							<span class="leave-dialog__after" data-testid="leave-after-{y.year}">
								{preview.years.length > 1
									? i18n.t('leave.dialog.afterYear', { year: y.year, days: n(y.availableAfter) })
									: i18n.t('leave.dialog.after', { days: n(y.availableAfter) })}
							</span>
						{/each}
					{:else if loading}
						{i18n.t('leave.dialog.loading')}
					{/if}
				</p>
			{/snippet}
		</DateRangeInput>

		{#if preview}
			<ul class="leave-dialog__days" data-testid="leave-days">
				{#each preview.days as day (day.key)}
					<li
						class={[
							'leave-dialog__day',
							{
								'leave-dialog__day--free': day.cost === 0,
								'leave-dialog__day--warn': day.reason === 'overlap'
							}
						]}
						data-testid="leave-day"
						data-date={day.key}
						data-cost={day.cost}
					>
						<span class="leave-dialog__date">{weekday(day.key)} {dm(day.key)}</span>
						<span class="leave-dialog__cost">{costText(day)}</span>
						<span class="leave-dialog__reason">{reasonText(day)}</span>
					</li>
				{/each}
			</ul>
		{/if}

		{#if previewError}
			<p class="leave-dialog__msg leave-dialog__msg--error">{previewError}</p>
		{/if}
		{#if preview?.pastLocked}
			<p class="leave-dialog__msg leave-dialog__msg--error" data-testid="leave-past">
				{i18n.t('leave.dialog.past')}
			</p>
		{/if}
		{#if preview && preview.overlaps.length > 0}
			<p class="leave-dialog__msg leave-dialog__msg--error" data-testid="leave-overlap">
				{i18n.t('leave.dialog.overlap', {
					dates: preview.overlaps
						.map((o) => (o.from === o.to ? dm(o.from) : `${dm(o.from)}–${dm(o.to)}`))
						.join(', ')
				})}
			</p>
		{:else if preview && preview.total <= 0}
			<p class="leave-dialog__msg" data-testid="leave-no-day">{i18n.t('leave.dialog.noWorkDay')}</p>
		{/if}
		{#each shortfalls as y (y.year)}
			<p class="leave-dialog__msg leave-dialog__msg--warn" data-testid="leave-shortfall">
				{i18n.t('leave.dialog.shortfall', { year: y.year, days: n(Math.abs(y.availableAfter)) })}
			</p>
		{/each}
		{#if preview && preview.years.some((y) => !y.hasAccount)}
			<p class="leave-dialog__msg">
				{i18n.t('leave.dialog.noAccount', {
					year: preview.years
						.filter((y) => !y.hasAccount)
						.map((y) => y.year)
						.join(', ')
				})}
			</p>
		{/if}
		{#if hasSick}
			<p class="leave-dialog__msg">{i18n.t('leave.dialog.sick')}</p>
		{/if}
		{#each preview?.colleagues ?? [] as c, i (i)}
			<p class="leave-dialog__msg" data-testid="leave-colleague">
				{i18n.t('leave.dialog.colleague', {
					name: c.name,
					dates: c.from === c.to ? dm(c.from) : `${dm(c.from)}–${dm(c.to)}`
				})}
			</p>
		{/each}
		{#if editing?.status === 'requested'}
			<p class="leave-dialog__msg" data-testid="leave-status-requested">
				{i18n.t('leave.dialog.statusRequested')}
			</p>
		{:else if preview?.needsApproval}
			<p class="leave-dialog__msg" data-testid="leave-needs-approval">
				{editing ? i18n.t('leave.dialog.reRequest') : i18n.t('leave.dialog.requestHint')}
			</p>
		{/if}

		<div class="field">
			<Label for="leave-note">{i18n.t('leave.dialog.note')}</Label>
			<Input
				id="leave-note"
				bind:value={note}
				maxlength={500}
				placeholder={i18n.t('leave.dialog.notePlaceholder')}
			/>
		</div>
	</div>
	{#snippet footer()}
		{#if editing}
			<Button
				type="button"
				variant="ghost"
				class="mr-auto text-[var(--danger)]"
				onclick={withdraw}
				data-testid="leave-withdraw"
			>
				{i18n.t('leave.dialog.withdraw')}
			</Button>
		{/if}
		<Button type="button" variant="outline" onclick={onClose}>{i18n.t('common.cancel')}</Button>
		<Button
			type="button"
			onclick={submit}
			disabled={blocked || saving || loading}
			data-testid="leave-save"
		>
			{saving
				? i18n.t('common.saving')
				: editing
					? i18n.t('common.save')
					: preview?.needsApproval
						? i18n.t('leave.dialog.request')
						: i18n.t('leave.dialog.submit')}
		</Button>
	{/snippet}
</AppDialog>

<style>
	.leave-dialog__total {
		margin: 0;
		display: flex;
		flex-wrap: wrap;
		gap: 4px 12px;
		font-size: 13px;
		color: var(--ink);
		min-height: 18px;
	}

	.leave-dialog__after {
		color: var(--slate);
	}

	.leave-dialog__days {
		list-style: none;
		margin: 0;
		padding: 4px 0;
		max-height: 220px;
		overflow-y: auto;
		border: 1px solid var(--line);
		border-radius: var(--r-2);
	}

	.leave-dialog__day {
		display: grid;
		grid-template-columns: 76px 24px minmax(0, 1fr);
		gap: 8px;
		padding: 3px 10px;
		font-size: 12px;
		color: var(--ink);
	}

	.leave-dialog__day--free {
		color: var(--mute);
	}

	.leave-dialog__day--warn {
		color: var(--danger);
	}

	.leave-dialog__date {
		font-variant-numeric: tabular-nums;
	}

	.leave-dialog__cost {
		font-weight: 700;
		text-align: center;
		font-family: var(--font-mono);
	}

	.leave-dialog__reason {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.leave-dialog__msg {
		margin: 0;
		font-size: 12px;
		color: var(--slate);
	}

	.leave-dialog__msg--warn {
		color: var(--warning);
		font-weight: 600;
	}

	.leave-dialog__msg--error {
		color: var(--danger);
		font-weight: 600;
	}
</style>
