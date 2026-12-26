<script lang="ts">
	import { untrack } from 'svelte';
	import AppDialog from '#lib/components/AppDialog.svelte';
	import ActivityPicker from '#lib/components/ActivityPicker.svelte';
	import ProjectCombobox from '#lib/components/ProjectCombobox.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import { DateTimeInput } from '#lib/components/datetime/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import { stopwatch } from '#lib/stopwatch.svelte.js';
	import { errorMessage } from '#lib/api.js';
	import { i18n } from '#lib/i18n/index.js';
	import { formatHMS } from '#lib/utils.js';
	import { fromInputs, lastBookingEnd, toDateInput, toTimeInput } from '#lib/datetime.js';
	import type { TimerDialogRequest } from '#lib/appstate.svelte.js';
	import type { Activity, Customer, Project, TimeEntry } from '#lib/types.js';
	import { toast } from 'svelte-sonner';
	import { switchTask } from '#lib/timer-actions.js';

	/**
	 * Starts the timer — also in the past, for a forgotten start — or edits the
	 * running one without stopping it: project, activity, description, billable
	 * and start time (specs/008). Or switches to the next task now, with its
	 * details (specs/012 US1).
	 */
	let {
		request,
		projects,
		customers,
		activities,
		entries,
		userId,
		internalLabel,
		notBefore = null,
		onClose,
		onStopAndSave
	}: {
		request: TimerDialogRequest;
		projects: Project[];
		customers: Customer[];
		activities: Activity[];
		entries: TimeEntry[];
		userId: string | undefined;
		internalLabel?: string;
		/** Stempeluhr: today's latest clock-in; "since the last entry" starts no earlier (specs/012). */
		notBefore?: number | null;
		onClose: () => void;
		/** Stops the timer and opens the booked entry (layout). */
		onStopAndSave: () => Promise<void> | void;
	} = $props();

	const MAX_BACK_MS = 24 * 60 * 60 * 1000;

	const editing = untrack(() => request.mode === 'edit');
	const switching = untrack(() => request.mode === 'switch');
	const openedAt = stopwatch.serverNow();

	const initialStart = untrack(() =>
		editing ? (stopwatch.startedAt ?? openedAt) : (request.startedAt ?? openedAt)
	);

	let projectId = $state<string | null>(
		untrack(() =>
			editing
				? stopwatch.projectId
				: switching
					? (request.projectId ?? null)
					: (request.projectId ?? stopwatch.projectId)
		)
	);
	let activityId = $state<string | null>(
		untrack(() => (editing ? stopwatch.activityId : (request.activityId ?? null)))
	);
	let description = $state(
		untrack(() => (editing ? stopwatch.description : (request.description ?? '')))
	);

	function projectDefault(id: string | null): boolean {
		return projects.find((p) => p.id === id)?.billable ?? true;
	}
	const initialBillable = untrack(() =>
		editing ? stopwatch.billable : (request.billable ?? null)
	);
	let billable = $state(untrack(() => initialBillable ?? projectDefault(projectId)));
	/** Billable stays the project's default unless the user ticks it. */
	let billableTouched = $state(untrack(() => initialBillable !== null));

	// The inputs show minutes; `exactStart` keeps seconds for a start that was
	// not typed (the timer's own, or a quick choice).
	let exactStart = $state(initialStart);
	let dateStr = $state(toDateInput(initialStart));
	let timeStr = $state(toTimeInput(initialStart));

	const pickedStart = $derived.by(() => {
		if (dateStr === toDateInput(exactStart) && timeStr === toTimeInput(exactStart)) {
			return exactStart;
		}
		return fromInputs(dateStr, timeStr);
	});

	function setStart(ts: number) {
		exactStart = ts;
		dateStr = toDateInput(ts);
		timeStr = toTimeInput(ts);
	}

	// Ticks the preview of the recorded time.
	let now = $state(stopwatch.serverNow());
	$effect(() => {
		const id = setInterval(() => (now = stopwatch.serverNow()), 1000);
		return () => clearInterval(id);
	});

	const startError = $derived.by(() => {
		void i18n.locale;
		if (!Number.isFinite(pickedStart)) return i18n.t('timer.startInvalid');
		if (pickedStart > now + 60_000) return i18n.t('timer.startInFuture');
		if (pickedStart < now - MAX_BACK_MS && pickedStart !== initialStart) {
			return i18n.t('timer.startTooOld');
		}
		return null;
	});

	/** What the timer will show with the picked start. */
	const previewMs = $derived.by(() => {
		if (!Number.isFinite(pickedStart)) return 0;
		if (editing) return stopwatch.elapsedMs() + (initialStart - pickedStart);
		return now - pickedStart;
	});
	const previewNegative = $derived(editing && previewMs < 0);

	const lastEnd = $derived(lastBookingEnd(entries, userId, now, notBefore));

	const quickChoices = $derived.by(() => {
		void i18n.locale;
		const base = stopwatch.serverNow();
		const items: { label: string; ts: number; testId: string }[] = [
			{ label: i18n.t('timer.dialog.now'), ts: base, testId: 'timer-start-now' },
			...[5, 15, 30].map((n) => ({
				label: i18n.t('timer.dialog.minutesAgo', { n }),
				ts: base - n * 60_000,
				testId: `timer-start-${n}`
			}))
		];
		if (lastEnd !== null) {
			items.push({
				label: i18n.t('timer.dialog.sinceLastEntry', { time: toTimeInput(lastEnd) }),
				ts: lastEnd,
				testId: 'timer-start-last'
			});
		}
		return items;
	});

	// The timer was stopped on another device: nothing left to edit or switch from.
	$effect(() => {
		if ((editing || switching) && stopwatch.state === 'idle') onClose();
	});

	let saving = $state(false);
	let error = $state<string | null>(null);

	const canSubmit = $derived(
		switching ? !!projectId && !saving : !!projectId && !startError && !previewNegative && !saving
	);

	function nameOf(id: string) {
		return projects.find((p) => p.id === id)?.title ?? '';
	}

	function changes() {
		const meta: Parameters<typeof stopwatch.update>[0] = {};
		if (projectId && projectId !== stopwatch.projectId) meta.projectId = projectId;
		if (activityId !== stopwatch.activityId) meta.activityId = activityId;
		if (description !== stopwatch.description) meta.description = description;
		if (billableTouched && billable !== stopwatch.billable) meta.billable = billable;
		if (pickedStart !== initialStart) meta.startedAt = pickedStart;
		return meta;
	}

	async function apply(): Promise<boolean> {
		if (!canSubmit) return false;
		saving = true;
		error = null;
		try {
			if (switching) {
				const ok = await switchTask(projectId!, nameOf, {
					activityId,
					description,
					billable: billableTouched ? billable : null
				});
				if (!ok) {
					error = stopwatch.error ?? i18n.t('timer.saveFailed');
					return false;
				}
			} else if (editing) {
				const meta = changes();
				if (Object.keys(meta).length > 0) await stopwatch.update(meta);
			} else {
				const ok = await stopwatch.start(projectId!, {
					activityId,
					description,
					billable: billableTouched ? billable : null,
					startedAt: pickedStart
				});
				if (!ok) {
					error = stopwatch.error ?? i18n.t('timer.startFailed');
					return false;
				}
			}
			return true;
		} catch (err) {
			error = errorMessage(err, i18n.t('timer.saveFailed'));
			return false;
		} finally {
			saving = false;
		}
	}

	async function handleSubmit() {
		if (await apply()) {
			if (editing) toast.success(i18n.t('timer.dialog.saved'));
			onClose();
		}
	}

	async function handleStop() {
		if (!(await apply())) return;
		onClose();
		await onStopAndSave();
	}
</script>

<AppDialog
	open={true}
	onOpenChange={(v) => {
		if (!v) onClose();
	}}
	maxWidth="sm:max-w-lg"
	bodyClass="flex flex-col gap-5"
	footerClass="sm:justify-start gap-3"
>
	{#snippet header()}
		<div data-testid="timer-dialog">
			<div class="eyebrow" style="margin-bottom:4px">{i18n.t('timer.dialog.eyebrow')}</div>
			<Dialog.Title class="text-base font-bold text-[var(--ink)]">
				{editing
					? i18n.t('timer.dialog.editTitle')
					: switching
						? i18n.t('timer.dialog.switchTitle')
						: i18n.t('timer.dialog.startTitle')}
			</Dialog.Title>
		</div>
	{/snippet}

	<div class="field">
		<Label for="timer-project">{i18n.t('entry.project')}</Label>
		<ProjectCombobox
			id="timer-project"
			projects={editing ? projects : projects.filter((p) => p.status !== 'done')}
			{customers}
			{internalLabel}
			bind:value={projectId}
			onSelect={(id) => {
				if (!billableTouched) billable = projectDefault(id);
			}}
		/>
	</div>

	<div class="field">
		<Label>{i18n.t('entry.activity')}</Label>
		<ActivityPicker {activities} bind:value={activityId} />
	</div>

	{#if !switching}
		<div class="field">
			<Label id="timer-start-label" for="timer-start-date">
				{editing ? i18n.t('timer.dialog.startedAt') : i18n.t('timer.dialog.startAt')}
			</Label>
			<DateTimeInput
				bind:date={dateStr}
				bind:time={timeStr}
				id="timer-start-date"
				timeId="timer-start-time"
				labelledby="timer-start-label"
				required
			/>
			<div class="timer-quick">
				{#each quickChoices as q (q.testId)}
					<button
						type="button"
						class="timer-quick__chip"
						data-testid={q.testId}
						onclick={() => setStart(q.ts)}
					>
						{q.label}
					</button>
				{/each}
			</div>
			<div class="timer-preview" data-testid="timer-preview">
				{#if startError}
					<span style="color:var(--danger)">{startError}</span>
				{:else if previewNegative}
					<span style="color:var(--danger)">{i18n.t('timer.startAfterRecorded')}</span>
				{:else}
					{i18n.t('timer.dialog.elapsedPreview')}
					<strong>{formatHMS(Math.max(0, Math.floor(previewMs / 1000)))}</strong>
				{/if}
			</div>
		</div>
	{/if}

	<div class="field">
		<Label for="timer-description">{i18n.t('entry.description')}</Label>
		<Textarea
			id="timer-description"
			bind:value={description}
			placeholder={i18n.t('timer.descPlaceholder')}
			rows={3}
		></Textarea>
	</div>

	<label
		style="display:flex;align-items:center;gap:var(--s-3);cursor:pointer;font-size:13px;color:var(--ink)"
	>
		<Checkbox
			bind:checked={billable}
			onCheckedChange={() => (billableTouched = true)}
			aria-label={i18n.t('entry.billable')}
		/>
		<span><strong>{i18n.t('entry.billable')}</strong></span>
		{#if !billable}<span class="badge badge--grey">{i18n.t('entry.badge.internal')}</span>{/if}
	</label>

	{#if error}
		<div role="alert" style="font-size:12px;color:var(--danger)">{error}</div>
	{/if}

	{#snippet footer()}
		{#if editing}
			<Button
				type="button"
				variant="outline"
				class="mr-auto border-transparent text-[var(--danger)]"
				disabled={!canSubmit}
				onclick={handleStop}
			>
				<svg width="12" height="12" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
					<rect x="3" y="3" width="18" height="18" rx="2" />
				</svg>
				{i18n.t('stopwatch.stopAndBookShort')}
			</Button>
		{/if}
		<Button type="button" variant="outline" onclick={onClose} class={editing ? '' : 'mr-auto'}>
			{i18n.t('common.cancel')}
		</Button>
		<Button
			type="button"
			variant="default"
			disabled={!canSubmit}
			onclick={handleSubmit}
			data-testid="timer-dialog-submit"
		>
			{#if editing}
				<svg
					width="14"
					height="14"
					viewBox="0 0 24 24"
					fill="none"
					stroke="currentColor"
					stroke-width="2.5"
					aria-hidden="true"
				>
					<polyline points="20 6 9 17 4 12" />
				</svg>
				{i18n.t('timer.dialog.apply')}
			{:else if switching}
				{i18n.t('timer.dialog.switch')}
			{:else}
				<svg width="12" height="12" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
					<polygon points="5 3 19 12 5 21 5 3" />
				</svg>
				{i18n.t('timer.dialog.start')}
			{/if}
		</Button>
	{/snippet}
</AppDialog>

<style>
	.timer-quick {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
		margin-top: 8px;
	}

	.timer-quick__chip {
		height: 26px;
		padding: 0 10px;
		border-radius: 999px;
		border: 1px solid var(--line);
		background: var(--white);
		color: var(--slate);
		font-size: 11px;
		font-weight: 600;
		cursor: pointer;
		transition:
			border-color 120ms,
			color 120ms;
	}

	.timer-quick__chip:hover {
		border-color: var(--wine);
		color: var(--wine);
	}

	.timer-preview {
		margin-top: 8px;
		font-size: 12px;
		color: var(--slate);
	}

	.timer-preview strong {
		font-family: var(--font-mono);
		color: var(--ink);
	}
</style>
