<script lang="ts">
	import AgentMarker from '#lib/components/agent/AgentMarker.svelte';
	import AttachmentButton from '#lib/components/files/AttachmentButton.svelte';
	import EntryContextMenu from '#lib/components/entries/EntryContextMenu.svelte';
	import EntryMenuButton from '#lib/components/entries/EntryMenuButton.svelte';
	import * as Popover from '#lib/components/ui/popover/index.js';
	import { getContext } from 'svelte';
	import { formatHoursShort, formatHM, getISOWeek, getMonday, sameDay } from '#lib/utils.js';
	import type { TimeEntry } from '#lib/types.js';
	import { errorText } from '#lib/api.js';
	import { listEntries } from '#lib/calls/entries.js';
	import { toTimeInput } from '#lib/datetime.js';
	import { latest } from '#lib/refresh.svelte.js';
	import { i18n } from '#lib/i18n/index.js';

	let { data } = $props();

	const weekdayShort = $derived(i18n.weekdayShortNames());
	const monthNames = $derived(i18n.monthNames());

	const openEditModal = getContext<(entry: TimeEntry) => void>('openEditModal');
	const openNewEntryModal = getContext<(projectId?: string) => void>('openNewEntryModal');
	const openDocs = getContext<(entry: TimeEntry) => void>('openDocs');

	let weekOffset = $state(0);

	/** The day `n` days after `day`. */
	const plus = (day: Date, n: number) =>
		new Date(day.getFullYear(), day.getMonth(), day.getDate() + n);

	// A number, so that a new `today` of the same week loads nothing.
	const asked = $derived(+plus(getMonday(data.today), weekOffset * 7));
	const week = latest(async () => {
		const monday = new Date(asked);
		return { monday, entries: await listEntries(monday, plus(monday, 7)) };
	});
	// The page goes on to the next week together with its entries.
	const shown = $derived(week.error ? null : week.value);
	const monday = $derived(shown?.monday ?? new Date(asked));
	const weekEntries = $derived(shown?.entries ?? []);
	const weekDays = $derived(Array.from({ length: 7 }, (_, i) => plus(monday, i)));
	const isoWeek = $derived(getISOWeek(monday));

	const activeProjectIds = $derived([...new Set(weekEntries.map((e) => e.projectId))]);

	function getProject(id: string) {
		return data.projects.find((p) => p.id === id);
	}
	function getCustomer(id: string | null) {
		return id ? data.customers.find((c) => c.id === id) : null;
	}

	const sumSec = (entries: TimeEntry[]) => entries.reduce((sum, e) => sum + e.durationSec, 0);
	const weekTotal = $derived(sumSec(weekEntries));
	const billableSec = $derived(sumSec(weekEntries.filter((e) => e.billable)));

	function prevWeek() {
		weekOffset -= 1;
	}
	function nextWeek() {
		weekOffset += 1;
	}
	function goToday() {
		weekOffset = 0;
	}

	// The cell whose card with the day's entries is open (one at a time).
	let openCell = $state<string | null>(null);

	function dayLabel(day: Date) {
		return `${weekdayShort[day.getDay()]} ${day.getDate()}. ${monthNames[day.getMonth()]}`;
	}

	function cellKey(pid: string, day: Date) {
		return `${pid}:${day.toISOString().slice(0, 10)}`;
	}

	function entriesForCell(projectId: string, day: Date) {
		return weekEntries.filter((e) => e.projectId === projectId && sameDay(e.date, day));
	}
</script>

<div class="page">
	<div class="page__header">
		<div>
			<h1 class="page__title">
				{i18n.t('time.title')} · {i18n.t('time.week')}
				{isoWeek}
			</h1>
			<p class="page__sub">
				{weekdayShort[monday.getDay()]}
				{monday.getDate()}. {monthNames[monday.getMonth()]} – {weekDays[6].getDate()}. {monthNames[
					weekDays[6].getMonth()
				]}
				{weekDays[6].getFullYear()}
			</p>
		</div>
		<div class="page__actions">
			<button class="btn btn--ghost" onclick={prevWeek}>
				<svg
					width="14"
					height="14"
					viewBox="0 0 24 24"
					fill="none"
					stroke="currentColor"
					stroke-width="2"
				>
					<polyline points="15 18 9 12 15 6" />
				</svg>
				{i18n.t('time.prevWeek')}
			</button>
			<button class="btn btn--ghost" onclick={goToday}>{i18n.t('time.today')}</button>
			<button class="btn btn--ghost" onclick={nextWeek}>
				{i18n.t('time.nextWeek')}
				<svg
					width="14"
					height="14"
					viewBox="0 0 24 24"
					fill="none"
					stroke="currentColor"
					stroke-width="2"
				>
					<polyline points="9 18 15 12 9 6" />
				</svg>
			</button>
			<button class="btn btn--primary" onclick={() => openNewEntryModal()}>
				<svg
					width="14"
					height="14"
					viewBox="0 0 24 24"
					fill="none"
					stroke="currentColor"
					stroke-width="2.5"
				>
					<line x1="12" y1="5" x2="12" y2="19" /><line x1="5" y1="12" x2="19" y2="12" />
				</svg>
				{i18n.t('time.addEntry')}
			</button>
		</div>
	</div>

	{#if week.error}
		<div class="alert alert--danger" role="alert">
			{i18n.t('attendance.error.load', { message: errorText(week.error) })}
		</div>
	{/if}

	<div class="stat-strip" style="margin-bottom:var(--s-5)">
		<div class="stat-strip__item">
			<span class="stat-strip__label">{i18n.t('time.targetActual', { n: isoWeek })}</span>
			<span class="stat-strip__value">
				{formatHoursShort(weekTotal)}<span class="unit">h</span>
			</span>
			<span class="stat-strip__meta">{i18n.t('time.targetHours', { h: 40 })}</span>
		</div>
		<div class="stat-strip__item">
			<span class="stat-strip__label">
				{i18n.t('time.costControl')}
				{monthNames[data.today.getMonth()]}
			</span>
			<span class="stat-strip__value">
				{formatHoursShort(data.monthSec)}<span class="unit">h</span>
			</span>
			<span class="stat-strip__meta">{i18n.t('time.monthRunning')}</span>
		</div>
		<div class="stat-strip__item">
			<span class="stat-strip__label">{i18n.t('time.bookingsThisWeek')}</span>
			<span class="stat-strip__value">{weekEntries.length}</span>
			<span class="stat-strip__meta">
				{i18n.t('time.billableHours', { h: formatHoursShort(billableSec) })}
			</span>
		</div>
	</div>

	<!-- Week grid (horizontal scroll on narrow screens) -->
	<div class="scroll-x week-scroll">
		<div class="week">
			<div class="week__hd">
				<div>{i18n.t('time.col.project')}</div>
				{#each weekDays as day (day.getTime())}
					<div class={sameDay(day, data.today) ? 'today' : ''}>
						{weekdayShort[day.getDay()]}
						<span class="day">{day.getDate()}</span>
					</div>
				{/each}
				<div>{i18n.t('time.col.total')}</div>
			</div>

			{#each activeProjectIds as pid (pid)}
				{const proj = $derived(getProject(pid))}
				{const cust = $derived(getCustomer(proj?.customerId ?? null))}
				<div class="week__row">
					<div>
						<div class="proj-cell">
							<div class="row gap-2">
								{#if cust}
									<div class="avatar-box sm" style="background:{cust.color}">
										{cust.initials}
									</div>
								{:else}
									<div class="avatar-box sm" style="background:#2B6CB0">AD</div>
								{/if}
								<div>
									<div class="ttl">{proj?.title ?? pid}</div>
									<div class="sub">{cust?.name ?? '—'}</div>
								</div>
							</div>
						</div>
					</div>
					{#each weekDays as day (day.getTime())}
						{const cellEntries = $derived(entriesForCell(pid, day))}
						{const sec = $derived(sumSec(cellEntries))}
						{const key = $derived(cellKey(pid, day))}
						<div>
							{#if sec > 0}
								<!-- The day's entries open in a card at the cell, so the grid never moves. -->
								<Popover.Root
									open={openCell === key}
									onOpenChange={(o) => (openCell = o ? key : openCell === key ? null : openCell)}
								>
									<Popover.Trigger>
										{#snippet child({ props })}
											<button
												{...props}
												type="button"
												class="week__cell week__cell--btn"
												data-testid="week-cell"
												data-key={key}
												aria-label={i18n.t('time.cell.open', {
													project: proj?.title ?? pid,
													day: dayLabel(day)
												})}
											>
												<div class="h {sameDay(day, data.today) ? 'wine' : ''}">
													{formatHM(sec)}
												</div>
											</button>
										{/snippet}
									</Popover.Trigger>
									<Popover.Content
										align="start"
										class="week-pop w-[min(380px,calc(100vw-24px))] gap-0 p-0"
										data-testid="week-cell-card"
									>
										<div class="week-pop__hd">
											<div class="week-pop__ttl">
												<strong>{proj?.title ?? pid}</strong>
												<span>{dayLabel(day)}</span>
											</div>
											<span class="week-pop__sum">{formatHM(sec)}</span>
										</div>
										<div class="week-pop__list">
											{#each cellEntries as entry (entry.id)}
												{const activity = $derived(
													entry.activityId
														? data.activities.find((a) => a.id === entry.activityId)
														: null
												)}
												<EntryContextMenu {entry}>
													{#snippet trigger({ props })}
														<div {...props} class="week-pop__entry" data-testid="week-entry">
															<div class="week-pop__body">
																<div class="week-pop__desc" title={entry.description || undefined}>
																	{entry.description || '—'}
																</div>
																<div class="week-pop__meta">
																	<span>
																		{toTimeInput(entry.startedAt)} · {formatHM(entry.durationSec)}
																	</span>
																	<AgentMarker via={entry.agentVia} />
																	{#if activity}
																		<span
																			class="week-pop__activity"
																			style="background:{activity.color}22;color:{activity.color}"
																		>
																			<span style="background:{activity.color}"></span>
																			{activity.name}
																		</span>
																	{/if}
																	{#if !entry.billable}
																		<span
																			class="badge badge--grey"
																			style="font-size:10px;padding:1px 5px"
																		>
																			{i18n.t('dashboard.badge.internal')}
																		</span>
																	{/if}
																</div>
															</div>
															<AttachmentButton
																count={entry.documentCount ?? 0}
																onclick={() => {
																	openCell = null;
																	openDocs(entry);
																}}
															/>
															<button
																class="btn btn--icon btn--sm btn--ghost"
																title={i18n.t('common.edit')}
																onclick={(ev) => {
																	ev.stopPropagation();
																	openCell = null;
																	openEditModal(entry);
																}}
															>
																<svg
																	width="11"
																	height="11"
																	viewBox="0 0 24 24"
																	fill="none"
																	stroke="currentColor"
																	stroke-width="2"
																>
																	<path
																		d="M11 4H4a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7"
																	/><path
																		d="M18.5 2.5a2.121 2.121 0 0 1 3 3L12 15l-4 1 1-4 9.5-9.5z"
																	/>
																</svg>
															</button>
															<EntryMenuButton {entry} />
														</div>
													{/snippet}
												</EntryContextMenu>
											{/each}
										</div>
									</Popover.Content>
								</Popover.Root>
							{:else}
								<div class="week__cell" data-testid="week-cell" data-key={key}>
									<div class="h empty">—</div>
								</div>
							{/if}
						</div>
					{/each}
					<div>{formatHM(sumSec(weekEntries.filter((e) => e.projectId === pid)))}</div>
				</div>
			{/each}

			{#if week.value && activeProjectIds.length === 0}
				<div style="padding:var(--s-8);text-align:center;color:var(--slate)">
					{i18n.t('time.emptyWeek')}
				</div>
			{/if}

			<div class="week__total-row">
				<div>{i18n.t('time.col.total')}</div>
				{#each weekDays as day (day.getTime())}
					{const sec = $derived(sumSec(weekEntries.filter((e) => sameDay(e.date, day))))}
					<div>{sec > 0 ? formatHM(sec) : '—'}</div>
				{/each}
				<div>{formatHM(weekTotal)}</div>
			</div>
		</div>
	</div>
</div>
