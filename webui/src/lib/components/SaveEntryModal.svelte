<script lang="ts">
	import AgentMarker from '#lib/components/agent/AgentMarker.svelte';
	import EntryHistory from '#lib/components/agent/EntryHistory.svelte';
	import * as v from 'valibot';
	import { EntrySchema } from '#lib/schemas/entry.js';
	import { untrack } from 'svelte';
	import type { Project, Customer, SaveModalData, Activity } from '#lib/types.js';
	import AppDialog from '#lib/components/AppDialog.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { DateInput, TimeInput } from '#lib/components/datetime/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import AttachmentsSection from '#lib/components/files/AttachmentsSection.svelte';
	import ProjectCombobox from '#lib/components/ProjectCombobox.svelte';
	import ActivityPicker from '#lib/components/ActivityPicker.svelte';
	import { stopwatch } from '#lib/stopwatch.svelte.js';
	import { errorMessage, errorText } from '#lib/api.js';
	import { fromInputs, toDateInput, toTimeInput } from '#lib/datetime.js';
	import type { PendingFile } from '#lib/uploads.js';
	import { toast } from 'svelte-sonner';
	import { i18n } from '#lib/i18n/index.js';

	let {
		modal,
		projects,
		customers,
		activities,
		onSave,
		onClose,
		onDiscard
	}: {
		modal: SaveModalData;
		projects: Project[];
		customers: Customer[];
		activities: Activity[];
		/** Saves the entry and resolves with its id; the dialog closes itself afterwards. */
		onSave: (data: {
			entryId?: string;
			projectId: string;
			activityId: string | null;
			durationSec: number;
			startedAt: number;
			description: string;
			billable: boolean;
		}) => Promise<string | undefined>;
		onClose: () => void;
		onDiscard?: () => void;
	} = $props();

	const isEdit = $derived(!!modal.entryId);

	/** Message key per field, from the last attempt to save. */
	let errors = $state.raw<v.FlatErrors<typeof EntrySchema>['nested']>();

	function pad(n: number) {
		return String(n).padStart(2, '0');
	}

	const initTs = untrack(
		() => modal.startedAt ?? (modal.durationMs > 0 ? Date.now() - modal.durationMs : Date.now())
	);
	const totalSec = untrack(() => Math.round((modal.durationMs ?? 0) / 1000));

	// ── Form state ───────────────────────────────────────────────
	let projectId = $state<string | null>(untrack(() => modal.projectId ?? null));
	let activityId = $state(untrack(() => modal.activityId ?? activities[0]?.id ?? ''));
	let description = $state(untrack(() => modal.description ?? ''));
	let billable = $state(untrack(() => modal.billable ?? true));
	let dateStr = $state(toDateInput(initTs));
	let startTime = $state(toTimeInput(initTs));
	/** 'running': no end yet — saving starts the timer at the start time (specs/008 US3). */
	let mode = $state<'duration' | 'end' | 'running'>('duration');
	let durationH = $state(Math.floor(totalSec / 3600));
	let durationM = $state(Math.floor((totalSec % 3600) / 60));
	let endTime = $state('');

	function computeEndTime(start: string, h: number, m: number): string {
		const [sh, sm] = start.split(':').map(Number);
		if (isNaN(sh) || isNaN(sm)) return '';
		const total = sh * 60 + sm + h * 60 + m;
		return `${pad(Math.floor(total / 60) % 24)}:${pad(total % 60)}`;
	}

	function computeDuration(start: string, end: string): { h: number; m: number } {
		const [sh, sm] = start.split(':').map(Number);
		const [eh, em] = end.split(':').map(Number);
		if ([sh, sm, eh, em].some(isNaN)) return { h: 0, m: 0 };
		let diff = eh * 60 + em - (sh * 60 + sm);
		if (diff <= 0) diff += 24 * 60;
		return { h: Math.floor(diff / 60), m: diff % 60 };
	}

	const computedEnd = $derived(
		mode === 'duration' ? computeEndTime(startTime, durationH, durationM) : endTime
	);

	const durationSec = $derived.by(() => {
		if (mode === 'duration') return durationH * 3600 + durationM * 60;
		const { h, m } = computeDuration(startTime, endTime);
		return h * 3600 + m * 60;
	});

	const computedDurationLabel = $derived.by(() => {
		void i18n.locale;
		if (mode === 'duration') return '';
		const h = Math.floor(durationSec / 3600);
		const m = Math.floor((durationSec % 3600) / 60);
		const hPart = h > 0 ? `${h} ${i18n.t('entry.hoursShort')} ` : '';
		return `${hPart}${m} ${i18n.t('entry.minutesShort')}`;
	});

	function switchMode(newMode: 'duration' | 'end' | 'running') {
		if (newMode === mode) return;
		if (newMode === 'end' && mode === 'duration') {
			endTime = computeEndTime(startTime, durationH, durationM);
		} else if (newMode === 'duration' && mode === 'end') {
			const { h, m } = computeDuration(startTime, endTime);
			durationH = h;
			durationM = m;
		} else if (newMode === 'end' && !endTime) {
			endTime = computeEndTime(startTime, durationH, durationM);
		}
		mode = newMode;
	}

	// `new Date('YYYY-MM-DD')` is UTC midnight: west of Greenwich that is the
	// previous day, so the parts are put together in local time.
	function buildStartedAt(): number {
		return fromInputs(dateStr, startTime);
	}

	let runError = $state<string | null>(null);

	/** "Still running": start the timer at the chosen start instead of booking. */
	async function handleStartRunning() {
		if (!projectId) return;
		runError = null;
		const startedAt = buildStartedAt();
		if (!Number.isFinite(startedAt)) return;
		saving = true;
		try {
			const ok = await stopwatch.start(projectId, {
				activityId: activityId || null,
				description,
				billable,
				startedAt
			});
			if (ok) onClose();
			else runError = stopwatch.error ?? i18n.t('timer.startFailed');
		} catch (err) {
			runError = errorMessage(err, i18n.t('timer.startFailed'));
		} finally {
			saving = false;
		}
	}

	// Files picked for a new entry upload once it exists (docu/feat/collaboration D1).
	let pendingFiles = $state<PendingFile[]>([]);
	let attachments = $state<{ uploadPending: (t: { entryId: string }) => Promise<number> } | null>(
		null
	);
	let saving = $state(false);

	async function handleSave() {
		if (mode === 'running') return handleStartRunning();
		const checked = v.safeParse(EntrySchema, {
			projectId: projectId ?? '',
			activityId,
			date: dateStr,
			startTime,
			durationSec
		});
		errors = checked.success ? undefined : v.flatten<typeof EntrySchema>(checked.issues).nested;
		if (!checked.success) return;

		saving = true;
		try {
			const id = await onSave({
				entryId: modal.entryId,
				projectId: checked.output.projectId,
				activityId,
				durationSec,
				startedAt: buildStartedAt(),
				description,
				billable
			});
			if (id && !isEdit && pendingFiles.some((p) => !p.error)) {
				await attachments?.uploadPending({ entryId: id });
				if (pendingFiles.some((p) => p.error)) toast.error(i18n.t('files.someFailed'));
			}
			onClose();
		} catch (err) {
			toast.error(errorText(err));
		} finally {
			saving = false;
		}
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
		<div>
			<div class="eyebrow" style="margin-bottom:4px">{i18n.t('entry.modalEyebrow')}</div>
			<Dialog.Title class="text-base font-bold text-[var(--ink)]">
				{modal.fromTimer && isEdit
					? i18n.t('entry.timerSaved')
					: isEdit
						? i18n.t('entry.edit')
						: i18n.t('entry.new')}
			</Dialog.Title>
		</div>
	{/snippet}

	<!-- Projekt -->
	<div class="field">
		<Label for="modal-project">{i18n.t('entry.project')}</Label>
		<ProjectCombobox
			id="modal-project"
			{projects}
			{customers}
			bind:value={projectId}
			invalid={Boolean(errors?.projectId?.[0])}
		/>
		{#if errors?.projectId?.[0]}<span style="font-size:11px;color:var(--danger)">
				{i18n.t(errors.projectId[0])}
			</span>{/if}
	</div>

	<!-- Activity -->
	<div class="field">
		<Label for="modal-activity">{i18n.t('entry.activity')}</Label>
		<ActivityPicker {activities} bind:value={activityId} />
		{#if errors?.activityId?.[0]}<span style="font-size:11px;color:var(--danger)">
				{i18n.t(errors.activityId[0])}
			</span>{/if}
	</div>

	<!-- Date + start time -->
	<div style="display:grid;grid-template-columns:1fr 1fr;gap:var(--s-4)">
		<div class="field">
			<Label for="modal-date">{i18n.t('entry.date')}</Label>
			<DateInput id="modal-date" bind:value={dateStr} required />
			{#if errors?.date?.[0]}<span style="font-size:11px;color:var(--danger)">
					{i18n.t(errors.date[0])}
				</span>{/if}
		</div>
		<div class="field">
			<Label for="modal-start">{i18n.t('entry.start')}</Label>
			<TimeInput id="modal-start" bind:value={startTime} />
			{#if errors?.startTime?.[0]}<span style="font-size:11px;color:var(--danger)">
					{i18n.t(errors.startTime[0])}
				</span>{/if}
		</div>
	</div>

	<!-- Mode toggle + time inputs -->
	<div class="field">
		<div style="display:flex;align-items:center;gap:0;margin-bottom:10px">
			<span
				style="font-size:11px;font-weight:700;letter-spacing:0.1em;text-transform:uppercase;color:var(--slate);margin-bottom:0;margin-right:12px"
			>
				{i18n.t('entry.durationAs')}
			</span>
			<div
				style="display:flex;border:1px solid var(--line);border-radius:var(--r-3);overflow:hidden;background:var(--white)"
			>
				<button
					type="button"
					onclick={() => switchMode('duration')}
					style="height:30px;padding:0 14px;font-size:12px;font-weight:600;border:none;background:{mode ===
					'duration'
						? 'var(--wine)'
						: 'transparent'};color:{mode === 'duration'
						? 'var(--white)'
						: 'var(--slate)'};cursor:pointer;transition:all 120ms"
				>
					{i18n.t('entry.durationMode')}
				</button>
				<button
					type="button"
					onclick={() => switchMode('end')}
					style="height:30px;padding:0 14px;font-size:12px;font-weight:600;border:none;background:{mode ===
					'end'
						? 'var(--wine)'
						: 'transparent'};color:{mode === 'end'
						? 'var(--white)'
						: 'var(--slate)'};cursor:pointer;transition:all 120ms"
				>
					{i18n.t('entry.endMode')}
				</button>
				{#if !isEdit}
					<button
						type="button"
						data-testid="entry-mode-running"
						onclick={() => switchMode('running')}
						style="height:30px;padding:0 14px;font-size:12px;font-weight:600;border:none;background:{mode ===
						'running'
							? 'var(--wine)'
							: 'transparent'};color:{mode === 'running'
							? 'var(--white)'
							: 'var(--slate)'};cursor:pointer;transition:all 120ms"
					>
						{i18n.t('entry.runningMode')}
					</button>
				{/if}
			</div>
		</div>

		{#if mode === 'duration'}
			<div style="display:flex;align-items:center;gap:8px">
				<Input
					id="modal-dur-h"
					type="number"
					min="0"
					max="23"
					bind:value={durationH}
					class="w-16 text-center font-mono"
				/>
				<span style="color:var(--slate);font-weight:700;font-size:13px">
					{i18n.t('entry.hoursShort')}
				</span>
				<Input
					id="modal-dur-m"
					type="number"
					min="0"
					max="59"
					bind:value={durationM}
					class="w-16 text-center font-mono"
				/>
				<span style="color:var(--slate);font-weight:700;font-size:13px">
					{i18n.t('entry.minutesShort')}
				</span>
				{#if computedEnd}<span style="margin-left:8px;font-size:12px;color:var(--slate)">
						{i18n.t('entry.endPreview')}
						<span style="font-family:var(--font-mono);font-weight:600">{computedEnd}</span>
					</span>{/if}
			</div>
		{:else if mode === 'running'}
			<p style="margin:0;font-size:12px;color:var(--slate)" data-testid="entry-running-hint">
				{#if stopwatch.state !== 'idle'}
					<span style="color:var(--danger)">{i18n.t('timer.alreadyRunning')}</span>
				{:else}
					{i18n.t('entry.runningHint')}
				{/if}
			</p>
			{#if runError}<span style="font-size:11px;color:var(--danger)">{runError}</span>{/if}
		{:else}
			<div style="display:flex;align-items:center;gap:8px">
				<Label
					for="modal-end"
					class="text-[13px] font-semibold tracking-normal whitespace-nowrap text-[var(--slate)] normal-case"
				>
					{i18n.t('entry.until')}
				</Label>
				<TimeInput id="modal-end" bind:value={endTime} class="w-36" />
				{#if computedDurationLabel}<span style="margin-left:4px;font-size:12px;color:var(--slate)">
						→ <span style="font-family:var(--font-mono);font-weight:600">
							{computedDurationLabel}
						</span>
					</span>{/if}
			</div>
		{/if}
		{#if errors?.durationSec?.[0]}<span
				style="font-size:11px;color:var(--danger);margin-top:4px;display:block"
			>
				{i18n.t(errors.durationSec[0])}
			</span>{/if}
	</div>

	<!-- Kommentar -->
	<div class="field">
		<div style="display:flex;align-items:center;gap:8px">
			<Label for="modal-description">{i18n.t('entry.description')}</Label>
			<AgentMarker via={modal.agentVia} />
		</div>
		<Textarea
			id="modal-description"
			bind:value={description}
			placeholder={i18n.t('entry.descPlaceholder')}
			rows={3}
		></Textarea>
	</div>

	<!-- Abrechenbar -->
	<label
		style="display:flex;align-items:center;gap:var(--s-3);cursor:pointer;font-size:13px;color:var(--ink)"
	>
		<Checkbox bind:checked={billable} aria-label={i18n.t('entry.billable')} />
		<span>
			<strong>{i18n.t('entry.billable')}</strong>
			<span style="color:var(--slate)">{i18n.t('entry.billableHint')}</span>
		</span>
		{#if !billable}<span class="badge badge--grey">
				{i18n.t('entry.badge.internal')}
			</span>{:else}<span class="badge badge--green badge--dot">
				{i18n.t('entry.badge.billable')}
			</span>{/if}
	</label>

	<!-- Anhänge -->
	<div class="field">
		<Label>{i18n.t('files.attachments')}</Label>
		<AttachmentsSection
			bind:this={attachments}
			target={modal.entryId ? { entryId: modal.entryId } : null}
			bind:pending={pendingFiles}
			allowNotes={Boolean(modal.entryId)}
			compact
		/>
	</div>

	{#if modal.entryId && !modal.fromTimer}
		<!-- Verlauf (specs/013 US5) -->
		<EntryHistory
			entryId={modal.entryId}
			{projects}
			{activities}
			open={modal.showHistory}
			onRestored={onClose}
		/>
	{/if}

	{#snippet footer()}
		<Button
			type="button"
			variant="outline"
			onclick={onDiscard ?? onClose}
			class="mr-auto border-transparent text-[var(--danger)]"
			title={modal.fromTimer
				? i18n.t('entry.discardTimer')
				: isEdit
					? i18n.t('entry.delete')
					: i18n.t('entry.discardInputs')}
		>
			<svg
				width="14"
				height="14"
				viewBox="0 0 24 24"
				fill="none"
				stroke="currentColor"
				stroke-width="2"
			>
				<polyline points="3 6 5 6 21 6" /><path
					d="M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6"
				/><path d="M10 11v6M14 11v6" /><path d="M9 6V4a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1v2" />
			</svg>
			{isEdit && !modal.fromTimer ? i18n.t('entry.delete') : i18n.t('common.discard')}
		</Button>
		<Button type="button" variant="outline" onclick={onClose}>{i18n.t('common.cancel')}</Button>
		<Button
			type="button"
			variant="default"
			onclick={handleSave}
			disabled={!projectId || saving || (mode === 'running' && stopwatch.state !== 'idle')}
		>
			{#if mode === 'running'}
				<svg width="12" height="12" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
					<polygon points="5 3 19 12 5 21 5 3" />
				</svg>
				{i18n.t('entry.startTimer')}
			{:else}
				<svg
					width="14"
					height="14"
					viewBox="0 0 24 24"
					fill="none"
					stroke="currentColor"
					stroke-width="2.5"
				>
					<polyline points="20 6 9 17 4 12" />
				</svg>
				{isEdit ? i18n.t('common.save') : i18n.t('entry.save')}
			{/if}
		</Button>
	{/snippet}
</AppDialog>
