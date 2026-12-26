<script lang="ts">
	import AgentMarker from '#lib/components/agent/AgentMarker.svelte';
	import { getContext } from 'svelte';
	import * as ContextMenu from '#lib/components/ui/context-menu/index.js';
	import LeaveDayItems from './LeaveDayItems.svelte';
	import { revertAgentDay } from '#lib/agent-actions.js';
	import LeaveSelectionBar from './LeaveSelectionBar.svelte';
	import { DaySelection } from '#lib/calendar-selection.svelte.js';
	import { errorText } from '#lib/api.js';
	import { loadMonth } from '#lib/calls/attendance.js';
	import { summarize } from '#lib/calls/entries.js';
	import { leaveBalance, listLeaves } from '#lib/calls/leave.js';
	import { latest } from '#lib/refresh.svelte.js';
	import { formatDays } from '#lib/leave/format.js';
	import { keyOf, daysInMonth } from '#lib/leave/dates.js';
	import type { AttendanceDay } from '#lib/types.js';
	import { formatHM, localDateKey, remainingTargetSec } from '#lib/utils.js';
	import { i18n } from '#lib/i18n/index.js';

	// Mon–Sun short labels for the calendar grid (locale-aware).
	const WEEKDAYS = $derived.by(() => {
		const sunFirst = i18n.weekdayShortNames();
		return [
			sunFirst[1],
			sunFirst[2],
			sunFirst[3],
			sunFirst[4],
			sunFirst[5],
			sunFirst[6],
			sunFirst[0]
		];
	});

	type DayKind =
		| 'holiday'
		| 'vacation'
		| 'closure'
		| 'sick'
		| 'other'
		| 'weekend'
		| 'business_trip'
		| 'work'
		| 'off';

	type CalendarCell = {
		date: Date;
		inMonth: boolean;
		isToday: boolean;
		isFuture: boolean;
		day: AttendanceDay | null;
	};

	/**
	 * Month of attendance: absences, holidays and the balance per day, plus the
	 * hours booked (specs/009 US2). Right-click on a day for its menu; a click
	 * opens its week. Leave (specs/010 US3): drag over days or Shift-click a
	 * range, then record it from the bar or the menu; a leave day's menu edits,
	 * halves or withdraws it.
	 */
	let {
		year,
		month,
		onShowWeek
	}: {
		year: number;
		month: number;
		onShowWeek: (day: Date) => void;
	} = $props();

	const now = new Date();

	const loaded = latest(async () => {
		const [from, to] = [keyOf(year, month, 1), keyOf(year, month, daysInMonth(year, month))];
		const [days, leaves, balance, booked] = await Promise.all([
			loadMonth(year, month),
			// Beside the month: without them it is still there.
			listLeaves(from, to).catch(() => []),
			leaveBalance(year).catch(() => null),
			summarize({
				by: ['day'],
				mine: true,
				from: new Date(year, month - 1, 1),
				to: new Date(year, month, 1)
			})
		]);
		return { from, days, leaves, balance, booked: new Map(booked.rows.map((r) => [r.day, r])) };
	});
	/** Null until the answer for this month is there; an older one stays while it loads again. */
	const shown = $derived(loaded.value?.from === keyOf(year, month, 1) ? loaded.value : null);
	/** The leave account of the year stays while its months go by. */
	const balance = $derived(loaded.value?.balance?.year === year ? loaded.value.balance : null);

	function leaveOn(key: string) {
		return shown?.leaves.find((l) => l.from <= key && key <= l.to) ?? null;
	}

	const selection = new DaySelection();

	function pad(n: number) {
		return String(n).padStart(2, '0');
	}

	function formatSaldo(sec: number) {
		void i18n.locale;
		const abs = Math.abs(sec);
		const h = Math.floor(abs / 3600);
		const m = Math.floor((abs % 3600) / 60);
		const sign = sec > 0 ? '+' : sec < 0 ? '−' : '±';
		if (sec === 0) return i18n.t('attendance.balanceZero');
		if (h > 0) return `${sign}${h}h ${pad(m)}m`;
		return `${sign}${m}m`;
	}

	function saldoColor(sec: number) {
		return sec > 0 ? 'var(--success)' : sec < 0 ? 'var(--danger)' : 'var(--mute)';
	}

	function dayKind(day: AttendanceDay): { kind: DayKind; label: string } {
		void i18n.locale;
		if (!day.isEmployed) {
			return { kind: 'off', label: '—' };
		}
		if (day.absence?.type === 'holiday') {
			const name = day.absence.note?.trim() || i18n.t('attendance.absence.holiday');
			return { kind: 'holiday', label: day.absence.halfDay ? `½ ${name}` : name };
		}
		if (day.absence?.type === 'vacation') {
			if (day.absence.kind === 'closure') {
				const name = day.absence.note?.trim() || i18n.t('attendance.absence.closure');
				return { kind: 'closure', label: day.absence.halfDay ? `½ ${name}` : name };
			}
			return {
				kind: 'vacation',
				label: day.absence.halfDay
					? i18n.t('calendar.half.vacation')
					: i18n.t('attendance.absence.vacation')
			};
		}
		if (day.absence?.type === 'sick') {
			return {
				kind: 'sick',
				label: day.absence.halfDay
					? i18n.t('calendar.half.sick')
					: i18n.t('attendance.absence.sick')
			};
		}
		if (day.absence?.type === 'other') {
			return {
				kind: 'other',
				label: day.absence.note?.trim() || i18n.t('attendance.absence.other')
			};
		}
		if (day.records.some((r) => r.type === 'business_trip')) {
			return { kind: 'business_trip', label: i18n.t('attendance.businessTrip') };
		}
		if (!day.isWorkDay) return { kind: 'weekend', label: i18n.t('attendance.day.weekend') };
		if (day.targetSec === 0 && day.creditSec === 0 && day.actualSec === 0) {
			return { kind: 'off', label: i18n.t('calendar.off') };
		}
		return { kind: 'work', label: i18n.t('attendance.day.work') };
	}

	const LEGEND_ITEMS = $derived.by((): { kind: DayKind; text: string }[] => {
		void i18n.locale;
		return [
			{ kind: 'work', text: i18n.t('attendance.day.work') },
			{ kind: 'holiday', text: i18n.t('attendance.absence.holiday') },
			{ kind: 'vacation', text: i18n.t('attendance.absence.vacation') },
			{ kind: 'closure', text: i18n.t('leave.legend.closure') },
			{ kind: 'sick', text: i18n.t('attendance.absence.sick') },
			{ kind: 'weekend', text: i18n.t('attendance.day.weekend') },
			{ kind: 'business_trip', text: i18n.t('attendance.businessTrip') }
		];
	});

	const KIND_STYLE: Record<DayKind, { bg: string; border: string; label: string }> = {
		holiday: { bg: 'var(--wine-tint)', border: 'var(--wine-soft)', label: 'var(--wine)' },
		vacation: { bg: 'var(--teal-tint)', border: 'var(--teal-soft)', label: 'var(--teal)' },
		closure: { bg: '#E4F3E8', border: '#8CC79F', label: '#2E7D4F' },
		sick: { bg: '#FEF3E2', border: '#E8C47A', label: 'var(--warning)' },
		other: { bg: 'var(--paper-2)', border: 'var(--line-strong)', label: 'var(--slate)' },
		weekend: { bg: 'var(--paper)', border: 'var(--line)', label: 'var(--mute)' },
		business_trip: { bg: '#EDE9FE', border: '#A78BFA', label: '#5B21B6' },
		work: { bg: 'var(--white)', border: 'var(--line)', label: 'var(--slate)' },
		off: { bg: 'var(--white)', border: 'var(--line)', label: 'var(--mute)' }
	};

	function buildGrid(days: AttendanceDay[]): CalendarCell[] {
		const byKey = new Map(days.map((d) => [localDateKey(d.date), d]));

		const first = new Date(year, month - 1, 1);
		const last = new Date(year, month, 0);
		const startPad = (first.getDay() + 6) % 7;
		const totalCells = Math.ceil((startPad + last.getDate()) / 7) * 7;

		const todayKey = localDateKey(now);
		const cells: CalendarCell[] = [];

		for (let i = 0; i < totalCells; i++) {
			const dayNum = i - startPad + 1;
			const date = new Date(year, month - 1, dayNum);
			const inMonth = dayNum >= 1 && dayNum <= last.getDate();
			const key = localDateKey(date);
			cells.push({
				date,
				inMonth,
				isToday: inMonth && key === todayKey,
				isFuture: key > todayKey,
				day: inMonth ? (byKey.get(key) ?? null) : null
			});
		}

		return cells;
	}

	const openNewEntryModal =
		getContext<(projectId?: string, startedAt?: number) => void>('openNewEntryModal');

	/** A day the leave dialog can start from: employed, a working day, not taken by an absence. */
	function canRecord(day: AttendanceDay) {
		if (!day.isEmployed || !day.isWorkDay) return false;
		if (!day.absence) return true;
		return day.absence.type === 'holiday' && day.absence.halfDay;
	}

	function canSick(day: AttendanceDay) {
		if (!day.isEmployed || !day.isWorkDay) return false;
		const a = day.absence;
		if (!a) return true;
		if (a.type === 'sick' || a.type === 'other') return false;
		return !(a.type === 'holiday' && !a.halfDay);
	}

	/** Half a day of leave or closure: the cell is filled half. */
	function halfFill(day: AttendanceDay, bg: string) {
		const a = day.absence;
		if (!a?.halfDay || (a.type !== 'vacation' && a.type !== 'holiday')) return bg;
		return `linear-gradient(135deg, ${bg} 50%, var(--white) 50%)`;
	}

	/** 09:00 of a day — the start offered for a new entry from the month. */
	function nineOn(day: Date) {
		return new Date(day.getFullYear(), day.getMonth(), day.getDate(), 9, 0).getTime();
	}
</script>

<svelte:window onpointerup={() => selection.release()} />

<div class="kalender-legend card" style="padding:12px 16px;margin-bottom:16px">
	<div class="kalender-legend__items">
		{#each LEGEND_ITEMS as item (item.kind)}
			{const s = $derived(KIND_STYLE[item.kind])}
			<span class="kalender-legend__item">
				<span class="kalender-legend__swatch" style="background:{s.bg};border-color:{s.border}"
				></span>
				{item.text}
			</span>
		{/each}
		<span class="kalender-legend__item" style="margin-left:auto;font-size:11px;color:var(--mute)">
			{i18n.t('calendar.legend.saldo')}
		</span>
	</div>
	<div class="kalender-legend__leave">
		{#if balance?.hasAccount}
			<span class="kalender-legend__balance" data-testid="month-leave-line">
				{i18n.t('leave.month.line', {
					year,
					available: formatDays(balance.available, i18n.locale),
					total: formatDays(
						balance.entitlementDays + balance.carryIn + balance.adjustmentsTotal,
						i18n.locale
					)
				})}
			</span>
		{/if}
		<span class="kalender-legend__hint">{i18n.t('leave.selection.hint')}</span>
	</div>
</div>

{#if loaded.error}
	<div class="card" style="padding:16px;color:var(--danger);font-size:13px;margin-bottom:12px">
		{i18n.t('attendance.error.load', { message: errorText(loaded.error) })}
	</div>
{/if}
{#if shown}
	{const cells = $derived(buildGrid(shown.days))}
	{const todayKey = $derived(localDateKey(now))}
	{const elapsed = $derived(shown.days.filter((d) => localDateKey(d.date) <= todayKey))}
	{const monthSaldo = $derived(elapsed.reduce((s, d) => s + d.saldoSec, 0))}
	{const monthTarget = $derived(elapsed.reduce((s, d) => s + remainingTargetSec(d), 0))}
	{const monthActual = $derived(elapsed.reduce((s, d) => s + d.actualSec, 0))}

	<div class="kalender-summary">
		<div class="card kalender-summary__card">
			<div class="eyebrow">{i18n.t('calendar.summary.month')}</div>
			<div class="kalender-summary__row">
				<div>
					<div class="kalender-summary__k">{i18n.t('calendar.summary.actual')}</div>
					<div class="kalender-summary__v">
						{Math.floor(monthActual / 3600)}h {pad(Math.floor((monthActual % 3600) / 60))}m
					</div>
				</div>
				<div>
					<div class="kalender-summary__k">{i18n.t('calendar.summary.target')}</div>
					<div class="kalender-summary__v">
						{Math.floor(monthTarget / 3600)}h {pad(Math.floor((monthTarget % 3600) / 60))}m
					</div>
				</div>
				<div>
					<div class="kalender-summary__k">{i18n.t('calendar.summary.balance')}</div>
					<div class="kalender-summary__v" style="color:{saldoColor(monthSaldo)}">
						{formatSaldo(monthSaldo)}
					</div>
				</div>
			</div>
		</div>
	</div>

	<div class="card kalender-grid-wrap">
		<div class="kalender-grid">
			{#each WEEKDAYS as wd (wd)}
				<div class="kalender-grid__head">{wd}</div>
			{/each}

			{#each cells as cell (cell.date.getTime())}
				{const day = $derived(cell.day)}
				{const meta = $derived(day ? dayKind(day) : null)}
				{const style = $derived(meta ? KIND_STYLE[meta.kind] : null)}
				{const key = $derived(localDateKey(cell.date))}
				{const booked = $derived(cell.inMonth ? shown.booked.get(key) : undefined)}
				{const leave = $derived(cell.inMonth ? leaveOn(key) : null)}
				<ContextMenu.Root>
					<ContextMenu.Trigger disabled={!cell.inMonth}>
						{#snippet child({ props })}
							<div
								{...props}
								class={[
									'kalender-cell',
									{
										'kalender-cell--outside': !cell.inMonth,
										'kalender-cell--today': cell.isToday,
										'kalender-cell--selected': selection.has(key),
										'kalender-cell--requested': leave?.status === 'requested'
									}
								]}
								data-testid="calendar-month-day"
								data-date={key}
								data-leave={leave ? leave.id : undefined}
								role="button"
								tabindex={cell.inMonth ? 0 : -1}
								onpointerdown={(e) => cell.inMonth && selection.press(key, e)}
								onpointerenter={() => cell.inMonth && selection.enter(key)}
								onclick={(e) => {
									if (!selection.click(key, e)) onShowWeek(cell.date);
								}}
								onkeydown={(e) => e.key === 'Enter' && onShowWeek(cell.date)}
								style={style && cell.inMonth && day
									? `background:${halfFill(day, style.bg)};border-color:${cell.isToday ? 'var(--wine)' : style.border}`
									: undefined}
							>
								<div class="kalender-cell__top">
									<span
										class={['kalender-cell__num', { 'kalender-cell__num--today': cell.isToday }]}
									>
										{cell.date.getDate()}
									</span>
									{#if booked?.durationSec}
										<span class="kalender-cell__booked" title={i18n.t('calendar.booked')}>
											{formatHM(booked.durationSec)} h
										</span>
										<AgentMarker via={booked.agentVia} compact />
									{/if}
								</div>

								{#if cell.inMonth && day}
									{#if meta && meta.kind !== 'work' && meta.kind !== 'off'}
										<div class="kalender-cell__type" style="color:{style?.label}">
											{leave?.status === 'requested' && meta.kind === 'vacation'
												? i18n.t('leave.requested.label')
												: meta.label}
										</div>
									{:else if meta?.kind === 'off'}
										<div class="kalender-cell__type" style="color:var(--mute)">—</div>
									{/if}

									{#if cell.isFuture}
										{#if day.creditSec > 0}
											<div
												class="kalender-cell__saldo"
												style="color:var(--teal)"
												title={i18n.t('calendar.planned')}
											>
												✓
											</div>
										{/if}
									{:else if day.saldoSec !== 0 || (day.actualSec > 0 && day.targetSec > 0)}
										<div class="kalender-cell__saldo" style="color:{saldoColor(day.saldoSec)}">
											{formatSaldo(day.saldoSec)}
										</div>
									{:else if day.creditSec > 0}
										<div
											class="kalender-cell__saldo"
											style="color:var(--teal)"
											title={i18n.t('calendar.credited')}
										>
											✓
										</div>
									{:else if meta?.kind === 'work' && day.actualSec > 0}
										<div class="kalender-cell__saldo" style="color:var(--mute)">
											{i18n.t('attendance.balanceZero')}
										</div>
									{/if}
								{/if}
							</div>
						{/snippet}
					</ContextMenu.Trigger>
					<ContextMenu.Content class="min-w-52" data-testid="calendar-day-menu">
						<ContextMenu.Item
							data-testid="day-new-entry"
							onSelect={() => openNewEntryModal(undefined, nineOn(cell.date))}
						>
							{i18n.t('calendar.day.newEntry')}
						</ContextMenu.Item>
						<ContextMenu.Item data-testid="day-show-week" onSelect={() => onShowWeek(cell.date)}>
							{i18n.t('calendar.day.showWeek')}
						</ContextMenu.Item>
						{#if day}
							<LeaveDayItems
								day={key}
								{leave}
								canRecord={canRecord(day)}
								canSick={canSick(day)}
								selection={selection.has(key) ? { from: selection.from!, to: selection.to! } : null}
							/>
						{/if}
						{#if booked?.agentVia}
							<ContextMenu.Separator />
							<ContextMenu.Item data-testid="agent-revert-day" onSelect={() => revertAgentDay(key)}>
								{i18n.t('agent.revertDay')}
							</ContextMenu.Item>
						{/if}
					</ContextMenu.Content>
				</ContextMenu.Root>
			{/each}
		</div>
	</div>
	<LeaveSelectionBar {selection} />
{:else if !loaded.error}
	<div class="card" style="padding:32px;text-align:center;color:var(--mute);font-size:13px">
		{i18n.t('calendar.loading')}
	</div>
{/if}

<style>
	.kalender-legend__items {
		display: flex;
		flex-wrap: wrap;
		gap: 12px 18px;
		align-items: center;
	}

	.kalender-legend__item {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		font-size: 11px;
		color: var(--slate);
		font-weight: 600;
	}

	.kalender-legend__leave {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 4px 18px;
		margin-top: 8px;
		font-size: 12px;
		color: var(--slate);
	}

	.kalender-legend__balance {
		font-weight: 600;
		color: var(--ink);
	}

	.kalender-legend__hint {
		color: var(--mute);
		font-size: 11px;
	}

	/* A request not decided yet (specs/010 phase 4). */
	.kalender-cell--requested {
		background-image: repeating-linear-gradient(
			135deg,
			rgb(61 90 115 / 0.16) 0 4px,
			transparent 4px 9px
		) !important;
	}

	.kalender-cell--selected {
		box-shadow: inset 0 0 0 2px var(--wine);
	}

	.kalender-legend__swatch {
		width: 12px;
		height: 12px;
		border-radius: 3px;
		border: 1px solid;
		flex-shrink: 0;
	}

	.kalender-summary {
		margin-bottom: 16px;
	}

	.kalender-summary__card {
		padding: 14px 16px;
	}

	.kalender-summary__row {
		display: flex;
		flex-wrap: wrap;
		gap: 20px 28px;
		margin-top: 8px;
	}

	.kalender-summary__k {
		font-size: 10px;
		color: var(--mute);
		margin-bottom: 2px;
	}

	.kalender-summary__v {
		font-size: 15px;
		font-weight: 700;
		font-family: var(--font-mono);
		color: var(--ink);
	}

	.kalender-grid-wrap {
		padding: 12px;
		overflow-x: auto;
	}

	.kalender-grid {
		display: grid;
		grid-template-columns: repeat(7, minmax(0, 1fr));
		gap: 6px;
		min-width: 560px;
	}

	.kalender-grid__head {
		text-align: center;
		font-size: 11px;
		font-weight: 700;
		color: var(--mute);
		padding: 4px 0 8px;
		text-transform: uppercase;
		letter-spacing: 0.04em;
	}

	.kalender-cell {
		min-height: 88px;
		border: 1px solid var(--line);
		border-radius: var(--r-2);
		padding: 6px 8px;
		display: flex;
		flex-direction: column;
		gap: 2px;
		background: var(--white);
		transition: box-shadow 120ms;
	}

	.kalender-cell--outside {
		opacity: 0.35;
		background: var(--paper);
		pointer-events: none;
	}

	.kalender-cell--today {
		box-shadow: 0 0 0 2px var(--wine-tint);
	}

	.kalender-cell__top {
		display: flex;
		justify-content: space-between;
		align-items: flex-start;
	}

	.kalender-cell__num {
		font-size: 13px;
		font-weight: 700;
		color: var(--ink);
		line-height: 1.2;
	}

	.kalender-cell {
		cursor: pointer;
		user-select: none;
	}

	.kalender-cell:focus-visible {
		outline: 2px solid var(--wine);
		outline-offset: 1px;
	}

	.kalender-cell__booked {
		font-family: var(--font-mono);
		font-size: 10px;
		font-weight: 600;
		color: var(--slate);
	}

	.kalender-cell__num--today {
		color: var(--wine);
	}

	.kalender-cell__type {
		font-size: 10px;
		font-weight: 600;
		line-height: 1.25;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.kalender-cell__saldo {
		margin-top: auto;
		font-size: 11px;
		font-weight: 700;
		font-family: var(--font-mono);
		line-height: 1.2;
	}

	@media (max-width: 720px) {
		.kalender-cell {
			min-height: 72px;
			padding: 4px 5px;
		}

		.kalender-cell__type {
			font-size: 9px;
		}

		.kalender-cell__saldo {
			font-size: 10px;
		}
	}
</style>
