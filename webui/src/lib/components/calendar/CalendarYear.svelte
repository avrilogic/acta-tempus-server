<script lang="ts">
	import * as ContextMenu from '#lib/components/ui/context-menu/index.js';
	import LeaveBalanceCard from '#lib/components/leave/LeaveBalanceCard.svelte';
	import LeaveDayItems from './LeaveDayItems.svelte';
	import LeaveSelectionBar from './LeaveSelectionBar.svelte';
	import { DaySelection } from '#lib/calendar-selection.svelte.js';
	import { errorText } from '#lib/api.js';
	import { leaveDays, listLeaves } from '#lib/calls/leave.js';
	import { browserQuery } from '#lib/refresh.svelte.js';
	import { i18n } from '#lib/i18n/index.js';
	import { daysInMonth, isoWeekday, keyOf } from '#lib/leave/dates.js';
	import { formatDayMonth } from '#lib/leave/format.js';
	import { editLeave, leaveDaysLabel } from '#lib/leave-actions.js';
	import { localDateKey } from '#lib/utils.js';
	import type { CostedDay } from '#lib/leave/days.js';
	import type { LeaveRow } from '#lib/leave/requests.js';

	/**
	 * The year (specs/010 US3 scenario 7, FR-011): twelve small months with
	 * leave, holidays and closures, a range selection as in the month, the
	 * year's balance and its leave beside them. One query for the whole year
	 * (D12); one day menu for all days, set by the day right-clicked.
	 */
	let { year, onShowMonth }: { year: number; onShowMonth: (month: Date) => void } = $props();

	const todayKey = localDateKey(new Date());
	const selection = new DaySelection();

	let data = $state.raw<{
		year: number;
		days: Map<string, CostedDay>;
		leaves: LeaveRow[];
		declined: LeaveRow[];
	} | null>(null);
	const resource = $derived.by(() => {
		const from = keyOf(year, 1, 1);
		const to = keyOf(year, 12, 31);
		return browserQuery(() => Promise.all([leaveDays(from, to), listLeaves(from, to, true)]));
	});
	let loadError = $state<string | null>(null);
	$effect(() => {
		const y = year;
		let live = true;
		resource
			.then(([days, leaves]) => {
				if (!live) return;
				data = {
					year: y,
					days: new Map(days.map((day) => [day.key, day])),
					leaves: leaves.filter((l) => l.status !== 'declined'),
					declined: leaves.filter((l) => l.status === 'declined')
				};
				loadError = null;
			})
			.catch((err) => {
				if (live) loadError = errorText(err);
			});
		return () => {
			live = false;
		};
	});

	const shown = $derived(data?.year === year ? data : null);

	const months = $derived(
		Array.from({ length: 12 }, (_, i) => {
			const month = i + 1;
			const pad = isoWeekday(keyOf(year, month, 1)) - 1;
			const keys = Array.from({ length: daysInMonth(year, month) }, (_, d) =>
				keyOf(year, month, d + 1)
			);
			return { month, pad, keys };
		})
	);

	const monthNames = $derived.by(() => {
		void i18n.locale;
		const tag = i18n.locale === 'en' ? 'en-GB' : 'de-DE';
		return Array.from({ length: 12 }, (_, i) =>
			new Date(year, i, 1).toLocaleDateString(tag, { month: 'long' })
		);
	});

	const weekdayLetters = $derived.by(() => {
		const names = i18n.weekdayShortNames();
		return [1, 2, 3, 4, 5, 6, 0].map((d) => names[d].replace('.', '').slice(0, 2));
	});

	type Kind =
		'leave' | 'requested' | 'closure' | 'holiday' | 'sick' | 'other' | 'free' | 'off' | 'work';

	function kindOf(day: CostedDay | undefined): { kind: Kind; half: boolean; title: string } {
		void i18n.locale;
		if (!day) return { kind: 'work', half: false, title: '' };
		const { input, cost } = day;
		if (!input.employed) return { kind: 'off', half: false, title: '' };
		if (input.absence && cost.absence > 0) {
			return {
				kind: input.absence.type,
				half: input.absence.half,
				title:
					input.absence.type === 'sick'
						? i18n.t('attendance.absence.sick')
						: input.absence.note || i18n.t('attendance.absence.other')
			};
		}
		if (input.closure && cost.closure > 0) {
			return {
				kind: 'closure',
				half: input.closure.half,
				title: input.closure.note || i18n.t('attendance.absence.closure')
			};
		}
		if (input.leave && cost.leave > 0) {
			const requested = input.leave.status === 'requested';
			return {
				kind: requested ? 'requested' : 'leave',
				half: input.leave.half,
				title: requested
					? i18n.t('leave.requested.label')
					: input.leave.half
						? i18n.t('calendar.half.vacation')
						: i18n.t('attendance.absence.vacation')
			};
		}
		if (input.holiday && input.workDay) {
			return {
				kind: 'holiday',
				half: input.holiday.half,
				title: input.holiday.name || i18n.t('attendance.absence.holiday')
			};
		}
		if (!input.workDay) return { kind: 'free', half: false, title: '' };
		return { kind: 'work', half: false, title: '' };
	}

	function leaveOn(key: string) {
		return shown?.leaves.find((l) => l.from <= key && key <= l.to) ?? null;
	}

	/** The day of the menu: set by the right-click before the menu opens. */
	let menuDay = $state<string | null>(null);
	const menuInfo = $derived.by(() => {
		if (!menuDay) return null;
		const day = shown?.days.get(menuDay);
		const leave = leaveOn(menuDay);
		const recordable =
			!!day &&
			day.input.employed &&
			day.input.workDay &&
			day.cost.capacity > 0 &&
			!day.input.leave &&
			day.cost.absence === 0 &&
			day.cost.closure < day.cost.capacity;
		const sickable =
			!!day &&
			day.input.employed &&
			day.input.workDay &&
			day.cost.capacity > 0 &&
			!day.input.absence;
		return { key: menuDay, leave, recordable, sickable };
	});

	function dayFromEvent(event: Event) {
		const el = (event.target as HTMLElement | null)?.closest<HTMLElement>('[data-date]');
		return el?.dataset.date ?? null;
	}

	/** Leave of the year, each with what it costs inside this year. */
	const yearLeave = $derived(
		(shown?.leaves ?? []).map((l) => {
			let cost = 0;
			for (const [key, day] of shown!.days) {
				if (key >= l.from && key <= l.to && day.input.leave?.id === l.id) cost += day.cost.leave;
			}
			return { leave: l, cost: Math.round(cost * 100) / 100 };
		})
	);

	const dm = (key: string) => formatDayMonth(key, i18n.locale);
</script>

<svelte:window onpointerup={() => selection.release()} />

{#if loadError}
	<div class="card" style="padding:16px;color:var(--danger);font-size:13px;margin-bottom:12px">
		{i18n.t('attendance.error.load', { message: loadError })}
	</div>
{/if}

<div class="cy" data-testid="calendar-year">
	<ContextMenu.Root>
		<ContextMenu.Trigger>
			{#snippet child({ props })}
				<div
					{...props}
					class="cy__months card"
					aria-busy={!shown}
					oncontextmenu={(e) => {
						menuDay = dayFromEvent(e);
						if (!menuDay) e.preventDefault();
					}}
				>
					{#each months as m (m.month)}
						<section class="cy__month">
							<button
								type="button"
								class="cy__month-name"
								onclick={() => onShowMonth(new Date(year, m.month - 1, 1))}
							>
								{monthNames[m.month - 1]}
							</button>
							<div class="cy__grid">
								{#each weekdayLetters as wd, i (i)}
									<span class="cy__wd">{wd}</span>
								{/each}
								{#each Array.from({ length: m.pad }, (_, i) => i) as i (i)}
									<span></span>
								{/each}
								{#each m.keys as key (key)}
									{const info = $derived(kindOf(shown?.days.get(key)))}
									<div
										class={[
											`cy__day cy__day--${info.kind}`,
											{
												'cy__day--half': info.half,
												'cy__day--today': key === todayKey,
												'cy__day--selected': selection.has(key)
											}
										]}
										data-testid="calendar-year-day"
										data-date={key}
										data-kind={info.kind}
										title={info.title || undefined}
										role="button"
										tabindex="-1"
										onpointerdown={(e) => selection.press(key, e)}
										onpointerenter={() => selection.enter(key)}
										onclick={(e) => {
											if (!selection.click(key, e)) {
												const leave = leaveOn(key);
												if (leave) editLeave(leave);
											}
										}}
										onkeydown={() => {}}
									>
										{Number(key.slice(8))}
									</div>
								{/each}
							</div>
						</section>
					{/each}
				</div>
			{/snippet}
		</ContextMenu.Trigger>
		<ContextMenu.Content class="min-w-52" data-testid="calendar-year-menu">
			{#if menuInfo}
				<ContextMenu.Label class="text-xs text-[var(--mute)]">{dm(menuInfo.key)}</ContextMenu.Label>
				<LeaveDayItems
					day={menuInfo.key}
					leave={menuInfo.leave}
					canRecord={menuInfo.recordable}
					canSick={menuInfo.sickable}
					selection={selection.has(menuInfo.key)
						? { from: selection.from!, to: selection.to! }
						: null}
				/>
			{/if}
		</ContextMenu.Content>
	</ContextMenu.Root>

	<aside class="cy__side">
		<LeaveBalanceCard {year} />
		<div class="card cy__list" data-testid="year-leave-list">
			<div class="eyebrow">{i18n.t('leave.year.title', { year })}</div>
			{#if shown && yearLeave.length === 0}
				<p class="cy__empty">{i18n.t('leave.year.empty')}</p>
			{/if}
			<ul>
				{#each yearLeave as item (item.leave.id)}
					<li>
						<button
							type="button"
							class="cy__row"
							data-testid="year-leave-row"
							onclick={() => editLeave(item.leave)}
						>
							<span class="cy__row-dates">
								{item.leave.from === item.leave.to
									? dm(item.leave.from)
									: `${dm(item.leave.from)} – ${dm(item.leave.to)}`}
							</span>
							<span class="cy__row-days">{leaveDaysLabel(item.cost)}</span>
							<span class="cy__row-status">
								{i18n.t(
									item.leave.status === 'requested'
										? 'leave.year.status.requested'
										: 'leave.year.status.approved'
								)}
							</span>
							{#if item.leave.note}
								<span class="cy__row-note">{item.leave.note}</span>
							{/if}
						</button>
					</li>
				{/each}
				{#each shown?.declined ?? [] as l (l.id)}
					<li class="cy__declined" data-testid="year-leave-declined">
						<span class="cy__row-dates">
							{l.from === l.to ? dm(l.from) : `${dm(l.from)} – ${dm(l.to)}`}
						</span>
						<span class="cy__row-status">{i18n.t('leave.year.status.declined')}</span>
						{#if l.decisionNote}
							<span class="cy__row-note">
								{i18n.t('leave.year.declinedReason', { note: l.decisionNote })}
							</span>
						{/if}
					</li>
				{/each}
			</ul>
		</div>
	</aside>
</div>
<LeaveSelectionBar {selection} />

<style>
	.cy {
		display: grid;
		grid-template-columns: minmax(0, 1fr) 320px;
		gap: 16px;
		align-items: start;
	}

	.cy__months {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
		gap: 18px 20px;
		padding: 16px;
		user-select: none;
	}

	.cy__month-name {
		border: none;
		background: none;
		padding: 0 0 6px;
		font-size: 12px;
		font-weight: 700;
		color: var(--ink);
		text-transform: capitalize;
		cursor: pointer;
	}

	.cy__month-name:hover {
		color: var(--wine);
	}

	.cy__grid {
		display: grid;
		grid-template-columns: repeat(7, minmax(0, 1fr));
		gap: 2px;
	}

	.cy__wd {
		font-size: 9px;
		font-weight: 700;
		color: var(--mute);
		text-align: center;
		padding-bottom: 2px;
	}

	.cy__day {
		aspect-ratio: 1;
		display: flex;
		align-items: center;
		justify-content: center;
		font-size: 10px;
		font-variant-numeric: tabular-nums;
		border-radius: 4px;
		color: var(--ink);
		cursor: pointer;
		--fill: transparent;
		background: var(--fill);
	}

	.cy__day--half {
		background: linear-gradient(135deg, var(--fill) 50%, transparent 50%);
	}

	.cy__day--free,
	.cy__day--off {
		color: var(--mute);
	}

	.cy__day--off {
		opacity: 0.45;
	}

	.cy__day--leave {
		--fill: #d4e0ea;
		color: var(--teal);
		font-weight: 700;
	}

	.cy__day--requested {
		--fill: repeating-linear-gradient(135deg, #d4e0ea 0 3px, transparent 3px 6px);
		color: var(--teal);
		font-weight: 700;
		outline: 1px dashed var(--teal-soft);
		outline-offset: -1px;
	}

	.cy__day--requested.cy__day--half {
		background: linear-gradient(135deg, #d4e0ea 50%, transparent 50%);
	}

	.cy__day--closure {
		--fill: #d3eedc;
		color: #2e7d4f;
		font-weight: 700;
	}

	.cy__day--holiday {
		--fill: var(--wine-tint);
		color: var(--wine);
	}

	.cy__day--sick {
		--fill: #fef3e2;
		color: var(--warning);
	}

	.cy__day--other {
		--fill: var(--paper-2);
	}

	.cy__day--today {
		box-shadow: inset 0 0 0 1.5px var(--wine);
	}

	.cy__day--selected {
		box-shadow: inset 0 0 0 2px var(--ink);
	}

	.cy__side {
		display: flex;
		flex-direction: column;
		gap: 16px;
	}

	.cy__list {
		padding: 14px 16px;
	}

	.cy__list ul {
		list-style: none;
		margin: 8px 0 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 4px;
	}

	.cy__empty {
		margin: 8px 0 0;
		font-size: 12px;
		color: var(--mute);
	}

	.cy__row {
		width: 100%;
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		gap: 2px 10px;
		text-align: left;
		padding: 6px 8px;
		border: 1px solid var(--line);
		border-radius: var(--r-2);
		background: var(--white);
		cursor: pointer;
		font-size: 12px;
	}

	.cy__row:hover {
		border-color: var(--teal-soft);
	}

	.cy__row-dates {
		font-weight: 700;
		color: var(--ink);
	}

	.cy__row-days {
		color: var(--teal);
		font-weight: 600;
	}

	.cy__declined {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		gap: 2px 10px;
		padding: 6px 8px;
		border: 1px dashed var(--line);
		border-radius: var(--r-2);
		font-size: 12px;
		color: var(--mute);
		text-decoration: none;
	}

	.cy__declined .cy__row-dates {
		text-decoration: line-through;
		color: var(--mute);
	}

	.cy__row-status,
	.cy__row-note {
		color: var(--mute);
		font-size: 11px;
	}

	@media (max-width: 960px) {
		.cy {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
