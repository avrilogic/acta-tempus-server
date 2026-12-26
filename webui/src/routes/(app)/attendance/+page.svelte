<script lang="ts">
	import { attendance } from '#lib/attendance.svelte.js';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import * as Select from '#lib/components/ui/select/index.js';
	import { can } from '#lib/store/user.js';
	import { errorMessage } from '#lib/api.js';
	import {
		addAbsence,
		clockIn,
		clockOut,
		correctRecord,
		deleteAbsence,
		deleteRecord,
		type AbsenceInput,
		type SessionType
	} from '#lib/calls/attendance.js';
	import { listLeaves } from '#lib/calls/leave.js';
	import { refreshAll } from '#lib/refresh.svelte.js';
	import type { AttendanceRecord, AttendanceDay, DayHint } from '#lib/types.js';
	import { getISOWeek, getMonday, localDateKey, remainingTargetSec } from '#lib/utils.js';
	import { i18n } from '#lib/i18n/index.js';
	import { confirmDialog } from '#lib/confirm.svelte.js';
	import AppDialog from '#lib/components/AppDialog.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { TimeInput } from '#lib/components/datetime/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import * as ToggleGroup from '#lib/components/ui/toggle-group/index.js';
	import { toast } from 'svelte-sonner';
	import { editLeave, recordLeave } from '#lib/leave-actions.js';

	let { data } = $props();

	function pad(n: number) {
		return String(n).padStart(2, '0');
	}
	function formatTime(ms: number) {
		const d = new Date(ms);
		return `${pad(d.getHours())}:${pad(d.getMinutes())}`;
	}
	function formatHM(sec: number) {
		const h = Math.floor(sec / 3600);
		const m = Math.floor((sec % 3600) / 60);
		return `${h}h ${pad(m)}m`;
	}
	function formatSaldo(sec: number) {
		const abs = Math.abs(sec);
		const h = Math.floor(abs / 3600);
		const m = Math.floor((abs % 3600) / 60);
		const sign = sec >= 0 ? '+' : '−';
		return h > 0 ? `${sign}${h}h ${pad(m)}m` : `${sign}${m}m`;
	}
	function saldoColor(sec: number) {
		return sec > 0 ? 'var(--green,#166534)' : sec < 0 ? 'var(--danger,#dc2626)' : 'var(--slate)';
	}
	function dateLabel(d: Date) {
		return d.toLocaleDateString('de-DE', { weekday: 'short', day: '2-digit', month: '2-digit' });
	}
	function absenceLabel(type: string, kind?: string) {
		void i18n.locale;
		// Leave from a company closure (specs/010 D6).
		if (kind === 'closure') return i18n.t('attendance.absence.closure');
		return (
			{
				vacation: i18n.t('attendance.absence.vacation'),
				sick: i18n.t('attendance.absence.sick'),
				holiday: i18n.t('attendance.absence.holiday'),
				other: i18n.t('attendance.absence.other')
			}[type] ?? type
		);
	}

	// ── Whose days: the own, or for admins a member's (specs/012 R13) ────────
	const me = $derived(data.currentUser?.id ?? '');
	const canSeeOthers = $derived($can('attendance:read:all') && data.members.length > 1);
	const viewingOther = $derived(data.viewed !== undefined);
	const person = $derived(data.viewed?.id ?? me);
	const personItems = $derived(
		data.members.map((u) => ({ value: u.id, label: `${u.firstName} ${u.lastName}`.trim() }))
	);

	function showPerson(id: string) {
		const url = resolve('/(app)/attendance') + (id === me ? '' : `?user=${encodeURIComponent(id)}`);
		// eslint-disable-next-line svelte/no-navigation-without-resolve
		void goto(url, { reset: false });
	}

	// ── Today in the mode of the day (specs/012) ──────────────────────────────
	const today = $derived(attendance.day);
	const mode = $derived(attendance.mode);

	function sourceNote(day: { mode: string; modeSource: string; modelName: string | null }) {
		void i18n.locale;
		const how =
			day.mode === 'entries' ? i18n.t('recording.mode.entries') : i18n.t('recording.mode.clock');
		const why =
			day.modeSource === 'person'
				? i18n.t('recording.source.person')
				: day.modeSource === 'model'
					? i18n.t('recording.source.model', { name: day.modelName ?? '' })
					: i18n.t('recording.source.organisation');
		return `${how} · ${why}`;
	}

	function hintLabel(hint: DayHint) {
		void i18n.locale;
		return i18n.t(`worktime.hint.${hint}`);
	}

	// ── Actions ───────────────────────────────────────────────────────────────
	let busy = $state(false);

	/** Makes the change and shows it; says why when it is refused. */
	async function change(call: () => Promise<unknown>): Promise<boolean> {
		busy = true;
		try {
			await call();
			await refreshAll();
			return true;
		} catch (err) {
			toast.error(errorMessage(err, i18n.t('entryMenu.failed')));
			return false;
		} finally {
			busy = false;
		}
	}

	const handleClockIn = (type: SessionType) => change(() => clockIn(type));

	function handleClockOut() {
		const open = attendance.openRecord;
		if (open) void change(() => clockOut(open.id));
	}

	// ── Correction dialog ─────────────────────────────────────────────────────
	let editRecord = $state<AttendanceRecord | null>(null);
	let editIn = $state('');
	let editOut = $state('');
	let editType = $state<SessionType>('work');
	let editNote = $state('');

	function openEdit(rec: AttendanceRecord) {
		editRecord = rec;
		editIn = formatTime(rec.clockedIn);
		editOut = rec.clockedOut ? formatTime(rec.clockedOut) : '';
		editType = rec.type;
		editNote = rec.note;
	}

	async function saveEdit() {
		const record = editRecord;
		if (!record) return;
		/** The typed time on the day of the session; nothing typed: stays as it is. */
		function at(time: string): number | undefined {
			if (!time) return undefined;
			const [h, m] = time.split(':').map(Number);
			return new Date(record!.date).setHours(h, m, 0, 0);
		}
		const saved = await change(() =>
			correctRecord(record.id, {
				clockedIn: at(editIn),
				clockedOut: at(editOut),
				type: editType,
				note: editNote
			})
		);
		if (saved) editRecord = null;
	}

	async function handleDelete(id: string) {
		if (!(await confirmDialog({ title: i18n.t('attendance.confirm.deleteSession') }))) return;
		if (await change(() => deleteRecord(id))) editRecord = null;
	}

	// ── Absence dialog ────────────────────────────────────────────────────────
	let absDay = $state<AttendanceDay | null>(null);
	let absType = $state<AbsenceInput['type']>('vacation');
	let absHalf = $state(false);
	let absNote = $state('');

	function openAbsence(day: AttendanceDay) {
		absDay = day;
		absType = 'vacation';
		absHalf = false;
		absNote = '';
	}

	async function saveAbsence() {
		if (!absDay) return;
		const date = localDateKey(absDay.date);
		const saved = await change(() =>
			addAbsence({ date, type: absType, halfDay: absHalf, note: absNote })
		);
		if (saved) absDay = null;
	}

	/** A day of leave is part of a range: it opens the leave dialog (specs/010 US3). */
	async function openLeave(day: AttendanceDay) {
		const key = localDateKey(day.date);
		try {
			const leave = (await listLeaves(key, key)).find((l) => l.id === day.absence?.id);
			if (leave) editLeave(leave);
		} catch (err) {
			toast.error(errorMessage(err, i18n.t('leave.toast.failed')));
		}
	}

	// ── Week/month balance ────────────────────────────────────────────────────
	const allDays = $derived(data.days.toReversed());

	const sum = (days: AttendanceDay[], of: (day: AttendanceDay) => number) =>
		days.reduce((total, day) => total + of(day), 0);
	const balance = (label: string, days: AttendanceDay[]) => ({
		label,
		target: sum(days, remainingTargetSec),
		actual: sum(days, (d) => d.actualSec),
		saldo: sum(days, (d) => d.saldoSec)
	});

	const balances = $derived.by(() => {
		void i18n.locale;
		const now = new Date();
		// Compared by its Monday, a week also holds across New Year.
		const week = localDateKey(getMonday(now));
		const month = localDateKey(now).slice(0, 7);
		return [
			balance(
				i18n.t('attendance.weekLabel', { n: getISOWeek(now) }),
				data.days.filter((d) => localDateKey(getMonday(d.date)) === week)
			),
			balance(
				now.toLocaleDateString('de-DE', { month: 'long', year: 'numeric' }),
				data.days.filter((d) => localDateKey(d.date).startsWith(month))
			)
		];
	});
</script>

<div class="page">
	<div class="page__header">
		<div>
			<h1 class="page__title">{i18n.t('attendance.title')}</h1>
			<p class="page__sub">{i18n.t('attendance.subtitle')}</p>
		</div>
		{#if !viewingOther}
			<div class="page__actions">
				<Button
					size="sm"
					data-testid="attendance-record-leave"
					onclick={() => recordLeave(localDateKey(new Date()))}
				>
					{i18n.t('leave.selection.record')}
				</Button>
			</div>
		{/if}
		{#if canSeeOthers}
			<div class="page__actions" data-testid="attendance-member">
				<Select.Root type="single" value={person} items={personItems} onValueChange={showPerson}>
					<Select.Trigger size="sm" class="w-[220px]" aria-label={i18n.t('attendance.member')}>
						{personItems.find((p) => p.value === person)?.label ?? i18n.t('attendance.member')}
					</Select.Trigger>
					<Select.Content>
						{#each personItems as person (person.value)}
							<Select.Item value={person.value} label={person.label} />
						{/each}
					</Select.Content>
				</Select.Root>
			</div>
		{/if}
	</div>

	{#if viewingOther}
		<p class="readonly-note" data-testid="attendance-readonly">
			{i18n.t('attendance.readonlyOther')}
		</p>
	{:else}
		<!-- ── Day card ─────────────────────────────────────────────────────────── -->
		<div class="card" style="margin-bottom:24px" data-testid="attendance-today" data-mode={mode}>
			<div
				style="display:flex;align-items:flex-start;justify-content:space-between;flex-wrap:wrap;gap:12px;margin-bottom:20px"
			>
				<div>
					<div class="eyebrow" style="margin-bottom:4px">{i18n.t('attendance.today')}</div>
					<div
						style="font-size:28px;font-weight:800;font-family:var(--font-mono);color:var(--ink);letter-spacing:-0.03em"
					>
						{formatHM(attendance.workedSec())}
					</div>
					{#if today && remainingTargetSec(today) > 0}
						{const target = $derived(remainingTargetSec(today))}
						{const saldo = $derived(attendance.workedSec() - target)}
						<div style="font-size:13px;color:var(--slate);margin-top:2px">
							{i18n.t('attendance.target', { duration: formatHM(target) })}
							<span style="font-weight:700;color:{saldoColor(saldo)}">
								{formatSaldo(saldo)}
							</span>
						</div>
					{/if}
					{#if today}
						<div class="day-facts" data-testid="today-facts">
							{#if today.firstStart !== null && today.lastEnd !== null}
								<span>
									{i18n.t('worktime.day.span', {
										from: formatTime(today.firstStart),
										to: formatTime(today.lastEnd)
									})}
								</span>
								<span>{i18n.t('worktime.day.break', { duration: formatHM(today.breakSec) })}</span>
							{/if}
							<span class="day-facts__source" data-testid="today-source">{sourceNote(today)}</span>
						</div>
						{#if today.hints.length > 0}
							<div class="day-hints">
								{#each today.hints as hint (hint)}
									<span class="day-hint" data-testid="day-hint-{hint}">{hintLabel(hint)}</span>
								{/each}
							</div>
						{/if}
					{/if}
				</div>

				<!-- Action buttons: the Stempeluhr only in the clock mode (specs/012 FR-011) -->
				{#if mode === 'clock'}
					<div style="display:flex;gap:8px;align-items:center">
						{#if attendance.status === 'idle'}
							<button
								class="btn btn--primary"
								onclick={() => handleClockIn('work')}
								disabled={busy}
							>
								<svg
									width="13"
									height="13"
									viewBox="0 0 24 24"
									fill="none"
									stroke="currentColor"
									stroke-width="2.5"
								>
									<line x1="12" y1="5" x2="12" y2="19" /><line x1="5" y1="12" x2="19" y2="12" />
								</svg>
								{i18n.t('attendance.clockIn')}
							</button>
							<button
								class="btn btn--ghost"
								onclick={() => handleClockIn('business_trip')}
								disabled={busy}
							>
								{i18n.t('attendance.businessTrip')}
							</button>
						{:else if attendance.status === 'working'}
							<div style="display:flex;align-items:center;gap:8px">
								<span class="badge badge--green badge--dot">
									{i18n.t('attendance.clockedInSince', {
										time: attendance.openRecord ? formatTime(attendance.openRecord.clockedIn) : ''
									})}{attendance.openRecord?.type === 'business_trip'
										? ` · ${i18n.t('attendance.businessTrip')}`
										: ''}
								</span>
								<button
									class="btn btn--ghost"
									onclick={handleClockOut}
									disabled={busy}
									style="border-color:var(--danger);color:var(--danger)"
								>
									<svg
										width="13"
										height="13"
										viewBox="0 0 24 24"
										fill="none"
										stroke="currentColor"
										stroke-width="2.5"
									>
										<rect x="3" y="3" width="18" height="18" rx="2" />
									</svg>
									{i18n.t('attendance.clockOut')}
								</button>
								<button
									class="btn btn--ghost"
									onclick={() => handleClockIn('work')}
									disabled={busy}
									style="opacity:0.6;font-size:12px"
								>
									{i18n.t('attendance.newSession')}
								</button>
							</div>
						{:else}
							<button class="btn btn--ghost" onclick={() => handleClockIn('work')} disabled={busy}>
								<svg
									width="13"
									height="13"
									viewBox="0 0 24 24"
									fill="none"
									stroke="currentColor"
									stroke-width="2.5"
								>
									<line x1="12" y1="5" x2="12" y2="19" /><line x1="5" y1="12" x2="19" y2="12" />
								</svg>
								{i18n.t('attendance.anotherSession')}
							</button>
						{/if}
					</div>
				{/if}
			</div>

			<!-- Today's timeline: worked blocks from entries, or the clock sessions -->
			{#if mode === 'entries'}
				{#if today && today.blocks.length > 0}
					<div style="display:flex;flex-direction:column;gap:4px" data-testid="today-blocks">
						{#each today.blocks as [start, end] (start)}
							<div class="block-row">
								<span class="block-row__time">{formatTime(start)} – {formatTime(end)}</span>
								<span style="color:var(--slate)">{formatHM(Math.round((end - start) / 1000))}</span>
							</div>
						{/each}
					</div>
				{:else}
					<div style="text-align:center;color:var(--mute);font-size:13px;padding:24px 0">
						{i18n.t('worktime.day.emptyEntries')}
					</div>
				{/if}
			{:else if attendance.records.length > 0}
				<div style="display:flex;flex-direction:column;gap:4px">
					{#each attendance.records as rec (rec.id)}
						<div
							style="display:flex;align-items:center;gap:10px;padding:6px 10px;background:var(--paper);border-radius:var(--r-2);font-size:12px"
						>
							<span
								style="font-family:var(--font-mono);color:var(--ink);font-weight:600;min-width:80px"
							>
								{formatTime(rec.clockedIn)} – {rec.clockedOut ? formatTime(rec.clockedOut) : '…'}
							</span>
							{#if rec.clockedOut}
								<span style="color:var(--slate)">
									{formatHM(Math.round((rec.clockedOut - rec.clockedIn) / 1000))}
								</span>
							{/if}
							{#if rec.type === 'business_trip'}
								<span class="badge badge--grey" style="font-size:10px">
									{i18n.t('attendance.businessTrip')}
								</span>
							{/if}
							{#if rec.note}
								<span
									style="color:var(--mute);flex:1;overflow:hidden;text-overflow:ellipsis;white-space:nowrap"
								>
									{rec.note}
								</span>
							{/if}
							{#if rec.unresolved}
								<span class="badge" style="background:#fef3c7;color:#92400e;font-size:10px">
									{i18n.t('attendance.unresolved')}
								</span>
							{/if}
							<button
								onclick={() => openEdit(rec)}
								style="margin-left:auto;background:none;border:none;cursor:pointer;color:var(--mute);padding:2px;border-radius:3px;display:flex"
								title={i18n.t('common.edit')}
							>
								<svg
									width="12"
									height="12"
									viewBox="0 0 24 24"
									fill="none"
									stroke="currentColor"
									stroke-width="2"
								>
									<path d="M11 4H4a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7" /><path
										d="M18.5 2.5a2.121 2.121 0 0 1 3 3L12 15l-4 1 1-4 9.5-9.5z"
									/>
								</svg>
							</button>
						</div>
					{/each}
				</div>
			{:else}
				<div style="text-align:center;color:var(--mute);font-size:13px;padding:24px 0">
					{i18n.t('attendance.emptyToday')}
				</div>
			{/if}
		</div>
	{/if}

	<!-- ── History ──────────────────────────────────────────────────────────── -->
	{#if allDays.length > 0}
		<div style="display:grid;grid-template-columns:1fr 1fr;gap:12px;margin-bottom:24px">
			{#each balances as { label, target, actual, saldo } (label)}
				<div class="card" style="padding:14px 16px">
					<div class="eyebrow" style="margin-bottom:6px">{label}</div>
					<div style="display:flex;gap:16px;flex-wrap:wrap">
						<div>
							<div class="balance__label">{i18n.t('attendance.targetShort')}</div>
							<div class="balance__value">{formatHM(target)}</div>
						</div>
						<div>
							<div class="balance__label">{i18n.t('attendance.actualShort')}</div>
							<div class="balance__value">{formatHM(actual)}</div>
						</div>
						<div>
							<div class="balance__label">{i18n.t('attendance.balanceShort')}</div>
							<div class="balance__value" style="color:{saldoColor(saldo)}">
								{formatSaldo(saldo)}
							</div>
						</div>
					</div>
				</div>
			{/each}
		</div>
	{/if}

	<!-- Time-account table -->
	<div class="card" style="padding:0;overflow:hidden">
		<div
			style="padding:14px 16px;border-bottom:1px solid var(--line);display:flex;align-items:center;gap:8px"
		>
			<h3 style="font-size:14px;font-weight:700;color:var(--ink);flex:1">
				{i18n.t('attendance.timeAccount')}
			</h3>
			<span style="font-size:12px;color:var(--mute)">{i18n.t('attendance.last60Days')}</span>
		</div>

		{#if allDays.length === 0}
			<div style="padding:32px;text-align:center;color:var(--mute);font-size:13px">
				{i18n.t('attendance.emptyHistory')}
			</div>
		{:else}
			<div style="overflow-x:auto">
				<table style="width:100%;border-collapse:collapse;font-size:12px">
					<thead>
						<tr style="background:var(--paper);border-bottom:1px solid var(--line)">
							<th
								style="padding:8px 12px;text-align:left;font-weight:700;color:var(--slate);white-space:nowrap"
							>
								{i18n.t('attendance.col.date')}
							</th>
							<th style="padding:8px 12px;text-align:left;font-weight:700;color:var(--slate)">
								{i18n.t('attendance.col.type')}
							</th>
							<th style="padding:8px 12px;text-align:left;font-weight:700;color:var(--slate)">
								{i18n.t('attendance.col.sessions')}
							</th>
							<th style="padding:8px 12px;text-align:right;font-weight:700;color:var(--slate)">
								{i18n.t('worktime.col.break')}
							</th>
							<th style="padding:8px 12px;text-align:right;font-weight:700;color:var(--slate)">
								{i18n.t('attendance.actualShort')}
							</th>
							<th style="padding:8px 12px;text-align:right;font-weight:700;color:var(--slate)">
								{i18n.t('attendance.targetShort')}
							</th>
							<th style="padding:8px 12px;text-align:right;font-weight:700;color:var(--slate)">
								{i18n.t('attendance.balanceShort')}
							</th>
							<th style="padding:8px 12px;text-align:right;font-weight:700;color:var(--slate)">
								{i18n.t('attendance.col.action')}
							</th>
						</tr>
					</thead>
					<tbody>
						{#each allDays as day (day.date.getTime())}
							{const isAbsence = $derived(!!day.absence)}
							{const hasRecords = $derived(day.records.length > 0)}
							<tr
								style="border-bottom:1px solid var(--line);transition:background 80ms"
								onmouseenter={(e) =>
									((e.currentTarget as HTMLElement).style.background = 'var(--paper)')}
								onmouseleave={(e) =>
									((e.currentTarget as HTMLElement).style.background = 'transparent')}
							>
								<td style="padding:8px 12px;white-space:nowrap;color:var(--ink);font-weight:600">
									{dateLabel(day.date)}
								</td>
								<td style="padding:8px 12px">
									{#if day.absence}
										<span class="badge badge--grey" style="font-size:10px">
											{absenceLabel(day.absence.type, day.absence.kind)}{day.absence.halfDay
												? ' ½'
												: ''}
										</span>
									{:else if day.records.some((r) => r.type === 'business_trip')}
										<span class="badge badge--grey" style="font-size:10px">
											{i18n.t('attendance.businessTrip')}
										</span>
									{:else if !day.isWorkDay}
										<span style="font-size:11px;color:var(--mute)">
											{i18n.t('attendance.day.weekend')}
										</span>
									{:else}
										<span style="font-size:11px;color:var(--mute)">
											{i18n.t('attendance.day.work')}
										</span>
									{/if}
									{#each day.hints as hint (hint)}
										<span class="day-hint day-hint--sm" data-testid="day-hint-{hint}">
											{hintLabel(hint)}
										</span>
									{/each}
								</td>
								<td style="padding:8px 12px">
									{#if day.mode === 'entries'}
										{#if day.blocks.length > 0}
											<div style="display:flex;flex-wrap:wrap;gap:3px">
												{#each day.blocks as [start, end] (start)}
													<span class="span-chip">{formatTime(start)}–{formatTime(end)}</span>
												{/each}
											</div>
										{:else}
											<span style="font-size:11px;color:var(--mute)">—</span>
										{/if}
									{:else if hasRecords}
										<div style="display:flex;flex-wrap:wrap;gap:3px">
											{#each day.records.filter((r) => !r.unresolved) as rec (rec.id)}
												<span
													style="font-family:var(--font-mono);font-size:11px;color:var(--slate);background:var(--paper);padding:1px 5px;border-radius:3px;white-space:nowrap"
												>
													{formatTime(rec.clockedIn)}–{rec.clockedOut
														? formatTime(rec.clockedOut)
														: '…'}
												</span>
											{/each}
										</div>
									{:else if isAbsence}
										<span style="font-size:11px;color:var(--mute)">—</span>
									{:else}
										<span style="font-size:11px;color:var(--mute)">—</span>
									{/if}
								</td>
								<td
									style="padding:8px 12px;text-align:right;font-family:var(--font-mono);color:var(--slate)"
								>
									{day.breakSec > 0 ? formatHM(day.breakSec) : '—'}
								</td>
								<td
									style="padding:8px 12px;text-align:right;font-family:var(--font-mono);font-weight:600;color:var(--ink)"
									title={sourceNote(day)}
									data-testid="day-actual"
								>
									{day.actualSec > 0 ? formatHM(day.actualSec) : '—'}
									{#if day.mode === 'entries' && day.presenceSec > 0}
										<div class="other-source">
											{i18n.t('worktime.other.clock', { duration: formatHM(day.presenceSec) })}
										</div>
									{:else if day.mode === 'clock' && day.entriesSec > 0}
										<div class="other-source">
											{i18n.t('worktime.other.entries', { duration: formatHM(day.entriesSec) })}
										</div>
									{/if}
								</td>
								<td
									style="padding:8px 12px;text-align:right;font-family:var(--font-mono);color:var(--slate)"
								>
									{#if day.absence?.type === 'holiday' && day.targetSec === 0}
										<span style="color:var(--mute)">{i18n.t('attendance.day.free')}</span>
									{:else if day.creditSec > 0}
										{#if remainingTargetSec(day) > 0}{formatHM(remainingTargetSec(day))}{/if}
										<span
											style="color:var(--mute)"
											title={i18n.t('attendance.credited', {
												duration: formatHM(day.creditSec)
											})}
										>
											✓ {formatHM(day.creditSec)}
										</span>
									{:else if day.targetSec > 0}
										{formatHM(day.targetSec)}
									{:else}
										<span style="color:var(--mute)">—</span>
									{/if}
								</td>
								<td
									style="padding:8px 12px;text-align:right;font-family:var(--font-mono);font-weight:700;color:{saldoColor(
										day.saldoSec
									)}"
								>
									{day.saldoSec !== 0
										? formatSaldo(day.saldoSec)
										: i18n.t('attendance.balanceZero')}
								</td>
								<td style="padding:8px 12px;text-align:right">
									<!-- A member's days are read-only for admins here (R13). -->
									<div style="display:flex;gap:4px;justify-content:flex-end" hidden={viewingOther}>
										{#if hasRecords}
											<button
												onclick={() => openEdit(day.records[day.records.length - 1])}
												style="background:none;border:none;cursor:pointer;color:var(--mute);padding:3px;border-radius:3px;display:flex"
												title={i18n.t('common.edit')}
												onmouseenter={(e) =>
													((e.currentTarget as HTMLElement).style.color = 'var(--ink)')}
												onmouseleave={(e) =>
													((e.currentTarget as HTMLElement).style.color = 'var(--mute)')}
											>
												<svg
													width="12"
													height="12"
													viewBox="0 0 24 24"
													fill="none"
													stroke="currentColor"
													stroke-width="2"
												>
													<path
														d="M11 4H4a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7"
													/><path d="M18.5 2.5a2.121 2.121 0 0 1 3 3L12 15l-4 1 1-4 9.5-9.5z" />
												</svg>
											</button>
										{/if}
										{#if day.absence && day.absence.userId !== null && day.absence.type === 'vacation' && !viewingOther}
											<button
												onclick={() => openLeave(day)}
												style="background:none;border:none;cursor:pointer;color:var(--mute);padding:3px;border-radius:3px;display:flex"
												title={i18n.t('leave.menu.edit')}
												data-testid="attendance-edit-leave"
												onmouseenter={(e) =>
													((e.currentTarget as HTMLElement).style.color = 'var(--teal)')}
												onmouseleave={(e) =>
													((e.currentTarget as HTMLElement).style.color = 'var(--mute)')}
											>
												<svg
													width="12"
													height="12"
													viewBox="0 0 24 24"
													fill="none"
													stroke="currentColor"
													stroke-width="2"
												>
													<path
														d="M11 4H4a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7"
													/><path d="M18.5 2.5a2.121 2.121 0 0 1 3 3L12 15l-4 1 1-4 9.5-9.5z" />
												</svg>
											</button>
										{:else if day.absence && day.absence.userId !== null && !viewingOther}
											<button
												onclick={() => change(() => deleteAbsence(day.absence!.id))}
												disabled={busy}
												style="background:none;border:none;cursor:pointer;color:var(--mute);padding:3px;border-radius:3px;display:flex"
												title="Abwesenheit entfernen"
												onmouseenter={(e) =>
													((e.currentTarget as HTMLElement).style.color = 'var(--danger)')}
												onmouseleave={(e) =>
													((e.currentTarget as HTMLElement).style.color = 'var(--mute)')}
											>
												<svg
													width="12"
													height="12"
													viewBox="0 0 24 24"
													fill="none"
													stroke="currentColor"
													stroke-width="2"
												>
													<polyline points="3 6 5 6 21 6" /><path
														d="M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6"
													/>
												</svg>
											</button>
										{:else if !day.absence && day.isWorkDay && !viewingOther}
											<button
												onclick={() => openAbsence(day)}
												style="background:none;border:none;cursor:pointer;color:var(--mute);padding:3px;border-radius:3px;display:flex;font-size:10px"
												title={i18n.t('attendance.absence.addTitle')}
												onmouseenter={(e) =>
													((e.currentTarget as HTMLElement).style.color = 'var(--wine)')}
												onmouseleave={(e) =>
													((e.currentTarget as HTMLElement).style.color = 'var(--mute)')}
											>
												<svg
													width="12"
													height="12"
													viewBox="0 0 24 24"
													fill="none"
													stroke="currentColor"
													stroke-width="2"
												>
													<rect x="3" y="4" width="18" height="18" rx="2" ry="2" /><line
														x1="16"
														y1="2"
														x2="16"
														y2="6"
													/><line x1="8" y1="2" x2="8" y2="6" /><line
														x1="3"
														y1="10"
														x2="21"
														y2="10"
													/>
												</svg>
											</button>
										{/if}
									</div>
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		{/if}
	</div>
</div>

<!-- ── Correction dialog ─────────────────────────────────────────────────── -->
<AppDialog
	open={editRecord !== null}
	onOpenChange={(open) => {
		if (!open) editRecord = null;
	}}
	title={i18n.t('attendance.editSession.title')}
	maxWidth="sm:max-w-md"
>
	<div style="display:grid;grid-template-columns:1fr 1fr;gap:12px">
		<div class="field">
			<Label for="edit-in">{i18n.t('attendance.clockIn')}</Label>
			<TimeInput id="edit-in" bind:value={editIn} inputClass="font-mono" />
		</div>
		<div class="field">
			<Label for="edit-out">{i18n.t('attendance.clockOut')}</Label>
			<TimeInput id="edit-out" bind:value={editOut} inputClass="font-mono" />
		</div>
	</div>
	<div class="field">
		<Label>{i18n.t('attendance.col.type')}</Label>
		<ToggleGroup.Root
			type="single"
			variant="outline"
			value={editType}
			onValueChange={(v) => v && (editType = v as typeof editType)}
			aria-label={i18n.t('attendance.col.type')}
		>
			<ToggleGroup.Item value="work">{i18n.t('attendance.day.work')}</ToggleGroup.Item>
			<ToggleGroup.Item value="business_trip">{i18n.t('attendance.businessTrip')}</ToggleGroup.Item>
		</ToggleGroup.Root>
	</div>
	<div class="field">
		<Label for="edit-note">{i18n.t('attendance.editSession.note')}</Label>
		<Input
			id="edit-note"
			bind:value={editNote}
			placeholder={i18n.t('attendance.editSession.notePlaceholder')}
		/>
	</div>
	{#snippet footer()}
		<Button
			variant="outline"
			class="mr-auto text-[var(--danger)]"
			onclick={() => editRecord && handleDelete(editRecord.id)}
		>
			{i18n.t('common.delete')}
		</Button>
		<Button variant="outline" onclick={() => (editRecord = null)}>{i18n.t('common.cancel')}</Button>
		<Button onclick={saveEdit} disabled={busy}>
			{busy ? i18n.t('common.saving') : i18n.t('common.save')}
		</Button>
	{/snippet}
</AppDialog>

<!-- ── Absence dialog ───────────────────────────────────────────────────── -->
<AppDialog
	open={absDay !== null}
	onOpenChange={(open) => {
		if (!open) absDay = null;
	}}
	title={i18n.t('attendance.absence.addTitle')}
	description={absDay ? dateLabel(absDay.date) : ''}
	maxWidth="sm:max-w-md"
>
	<div class="field">
		<Label>{i18n.t('attendance.col.type')}</Label>
		<ToggleGroup.Root
			type="single"
			variant="outline"
			value={absType}
			onValueChange={(v) => v && (absType = v as typeof absType)}
			aria-label={i18n.t('attendance.col.type')}
		>
			<ToggleGroup.Item value="vacation">{i18n.t('attendance.absence.vacation')}</ToggleGroup.Item>
			<ToggleGroup.Item value="sick">{i18n.t('attendance.absence.sick')}</ToggleGroup.Item>
			<ToggleGroup.Item value="other">{i18n.t('attendance.absence.other')}</ToggleGroup.Item>
		</ToggleGroup.Root>
	</div>
	<div class="flex items-center gap-2">
		<Checkbox id="abs-half" bind:checked={absHalf} />
		<Label for="abs-half" class="text-[13px] font-normal tracking-normal normal-case">
			{i18n.t('attendance.absence.halfDay')}
		</Label>
	</div>
	<div class="field">
		<Label for="abs-note">{i18n.t('attendance.absence.noteOptional')}</Label>
		<Input
			id="abs-note"
			bind:value={absNote}
			placeholder={i18n.t('attendance.editSession.notePlaceholder')}
		/>
	</div>
	{#snippet footer()}
		<Button variant="outline" onclick={() => (absDay = null)}>{i18n.t('common.cancel')}</Button>
		<Button onclick={saveAbsence} disabled={busy}>
			{busy ? i18n.t('common.saving') : i18n.t('attendance.absence.submit')}
		</Button>
	{/snippet}
</AppDialog>

<style>
	.balance__label {
		margin-bottom: 1px;
		font-size: 10px;
		color: var(--mute);
	}

	.balance__value {
		font-size: 14px;
		font-weight: 700;
		font-family: var(--font-mono);
	}

	.day-facts {
		display: flex;
		flex-wrap: wrap;
		gap: 4px 12px;
		margin-top: 6px;
		font-size: 12px;
		color: var(--slate);
	}

	.day-facts__source {
		color: var(--mute);
	}

	.day-hints {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
		margin-top: 8px;
	}

	.day-hint {
		display: inline-block;
		padding: 2px 8px;
		border-radius: 999px;
		background: #fef3c7;
		color: #92400e;
		font-size: 11px;
		font-weight: 600;
	}

	.day-hint--sm {
		margin-left: 4px;
		padding: 1px 6px;
		font-size: 10px;
	}

	.other-source {
		font-size: 10px;
		font-weight: 400;
		color: var(--mute);
		white-space: nowrap;
	}

	.span-chip {
		font-family: var(--font-mono);
		font-size: 11px;
		color: var(--slate);
		background: var(--paper);
		padding: 1px 5px;
		border-radius: 3px;
		white-space: nowrap;
	}

	.block-row {
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 6px 10px;
		background: var(--paper);
		border-radius: var(--r-2);
		font-size: 12px;
	}

	.block-row__time {
		font-family: var(--font-mono);
		color: var(--ink);
		font-weight: 600;
		min-width: 80px;
	}

	.readonly-note {
		margin: 0 0 16px;
		font-size: 12px;
		color: var(--slate);
	}
</style>
