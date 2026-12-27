<script lang="ts">
	import LeaveCard from '#lib/components/leave/LeaveCard.svelte';
	import AttachmentButton from '#lib/components/files/AttachmentButton.svelte';
	import EntryContextMenu from '#lib/components/entries/EntryContextMenu.svelte';
	import EntryMenuButton from '#lib/components/entries/EntryMenuButton.svelte';
	import ProjectCombobox from '#lib/components/ProjectCombobox.svelte';
	import { resolve } from '$app/paths';
	import { i18n } from '#lib/i18n/index.js';
	import { getContext, untrack } from 'svelte';
	import { stopwatch } from '#lib/stopwatch.svelte.js';
	import { errorMessage } from '#lib/api.js';
	import { toast } from 'svelte-sonner';
	import { toTimeInput } from '#lib/datetime.js';
	import { noFill } from '#lib/no-fill.js';
	import type { TimerDialogRequest } from '#lib/appstate.svelte.js';
	import { formatHMS, formatHM, getISOWeek } from '#lib/utils.js';
	import { attendance } from '#lib/attendance.svelte.js';
	import type { Project, TimeEntry } from '#lib/types.js';
	import AgentMarker from '#lib/components/agent/AgentMarker.svelte';

	let { data } = $props();

	const openEditModal = getContext<(entry: TimeEntry) => void>('openEditModal');
	const openNewEntryModal = getContext<(projectId?: string) => void>('openNewEntryModal');
	const stopAndSave = getContext<() => void>('stopAndSave');
	const openDocs = getContext<(entry: TimeEntry) => void>('openDocs');
	const openTimerDialog =
		getContext<(request?: Partial<TimerDialogRequest>) => void>('openTimerDialog');

	// Description of the running timer, typed while it runs and saved when the
	// field is left (specs/008 US1). Another device's change shows up unless
	// the user is typing.
	let heroDescription = $state(stopwatch.description);
	let heroDescFocused = $state(false);
	$effect(() => {
		const current = stopwatch.description;
		untrack(() => {
			if (!heroDescFocused) heroDescription = current;
		});
	});
	async function saveHeroDescription() {
		const value = heroDescription;
		heroDescFocused = false;
		if (stopwatch.state === 'idle' || value === stopwatch.description) return;
		try {
			await stopwatch.update({ description: value });
		} catch (err) {
			toast.error(errorMessage(err, i18n.t('timer.saveFailed')));
		}
	}

	// Ticker for live display
	let tick = $state(0);
	let msTick = $state(0);
	$effect(() => {
		if (stopwatch.state !== 'running') return;
		const id1 = setInterval(() => {
			tick = tick + 1;
		}, 1000);
		const id2 = setInterval(() => {
			msTick = msTick + 1;
		}, 67);
		return () => {
			clearInterval(id1);
			clearInterval(id2);
		};
	});

	const elapsedMs = $derived.by(() => {
		void tick;
		void msTick;
		return stopwatch.elapsedMs();
	});

	const elapsedSec = $derived(Math.floor(elapsedMs / 1000));
	const heroTime = $derived(formatHMS(elapsedSec));
	const heroMs = $derived(String(Math.floor((elapsedMs % 1000) / 10)).padStart(2, '0'));

	// Done projects are not offered for a new timer.
	const pickableProjects = $derived(data.projects.filter((p) => p.status !== 'done'));

	const swProject = $derived(
		stopwatch.projectId ? data.projects.find((p) => p.id === stopwatch.projectId) : null
	);
	const swCustomer = $derived.by(() => {
		void i18n.locale;
		if (!swProject) return null;
		if (swProject.customerId) {
			return data.customers.find((c) => c.id === swProject.customerId) ?? null;
		}
		return {
			name: data.organization?.name ?? i18n.t('common.internal'),
			color: '#2B6CB0',
			initials: 'AD'
		};
	});

	const sumSec = (entries: TimeEntry[]) => entries.reduce((sum, e) => sum + e.durationSec, 0);
	const todaySecTotal = $derived(sumSec(data.entries));
	const todayBillableSec = $derived(sumSec(data.entries.filter((e) => e.billable)));

	function getProject(id: string) {
		return data.projects.find((p) => p.id === id);
	}
	function getCustomer(id: string | null) {
		return id ? data.customers.find((c) => c.id === id) : null;
	}

	/** Bookings can point at a project that is gone. */
	const known = (project: Project | undefined): project is Project => project !== undefined;

	const projectDist = $derived.by(() => {
		const secOf = new Map<string, number>();
		for (const e of data.entries) {
			secOf.set(e.projectId, (secOf.get(e.projectId) ?? 0) + e.durationSec);
		}
		return [...secOf.keys()]
			.map(getProject)
			.filter(known)
			.map((project) => ({ project, sec: secOf.get(project.id) ?? 0 }))
			.sort((a, b) => b.sec - a.sec);
	});

	const recentProjects = $derived(data.recentProjects.map(getProject).filter(known));

	const todayLabel = $derived.by(() => {
		void i18n.locale;
		return i18n.formatDateLong(data.today);
	});
	const monthLabel = $derived.by(() => {
		void i18n.locale;
		const names = i18n.monthNames();
		return `${names[data.today.getMonth()]} ${data.today.getFullYear()}`;
	});
	const isoWeek = $derived(getISOWeek(data.today));

	const todayAbsence = $derived(attendance.todayAbsence ?? data.attendance?.todayAbsence ?? null);

	const isOrgWorkDay = $derived.by(() => {
		const days = data.organization?.workDays;
		return !days?.length || days.includes(data.today.getDay() || 7);
	});

	type DayHintTone = 'holiday' | 'vacation' | 'sick' | 'other' | 'weekend' | 'trip';

	const todayDayHint = $derived.by((): { tone: DayHintTone; text: string } | null => {
		void i18n.locale;
		const abs = todayAbsence;
		if (abs?.type === 'holiday') {
			const name = abs.note?.trim();
			return {
				tone: 'holiday',
				text: name
					? i18n.t('dashboard.hint.holidayNamed', { name })
					: i18n.t('dashboard.hint.holiday')
			};
		}
		if (abs?.type === 'vacation') {
			return {
				tone: 'vacation',
				text: abs.halfDay
					? i18n.t('dashboard.hint.vacationHalf')
					: i18n.t('dashboard.hint.vacation')
			};
		}
		if (abs?.type === 'sick') {
			return {
				tone: 'sick',
				text: abs.halfDay ? i18n.t('dashboard.hint.sickHalf') : i18n.t('dashboard.hint.sick')
			};
		}
		if (abs?.type === 'other') {
			const note = abs.note?.trim();
			return {
				tone: 'other',
				text: note
					? i18n.t('dashboard.hint.absentNamed', { note })
					: i18n.t('dashboard.hint.absent')
			};
		}
		if (attendance.records.some((r) => r.type === 'business_trip')) {
			return { tone: 'trip', text: i18n.t('dashboard.hint.businessTrip') };
		}
		if (!isOrgWorkDay) {
			return { tone: 'weekend', text: i18n.t('dashboard.hint.weekend') };
		}
		return null;
	});
</script>

<div class="page">
	<!-- Page header -->
	<div class="page__header">
		<div>
			<h1 class="page__title">{todayLabel}</h1>
			<p class="page__sub">
				{#if todaySecTotal > 0}
					{i18n.t('dashboard.greeting', {
						name: data.currentUser?.firstName ?? '',
						hours: i18n.formatHoursShort(todaySecTotal)
					})}
				{:else}
					{i18n.t('dashboard.greetingEmpty', {
						name: data.currentUser?.firstName ?? ''
					})}
				{/if}
			</p>
		</div>
		<div class="page__actions">
			<a href={resolve('/(app)/time')} class="btn btn--ghost">
				<svg
					width="14"
					height="14"
					viewBox="0 0 24 24"
					fill="none"
					stroke="currentColor"
					stroke-width="2"
				>
					<rect x="3" y="4" width="18" height="18" rx="2" /><line
						x1="16"
						y1="2"
						x2="16"
						y2="6"
					/><line x1="8" y1="2" x2="8" y2="6" /><line x1="3" y1="10" x2="21" y2="10" />
				</svg>
				{i18n.t('dashboard.viewWeek')}
			</a>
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
				{i18n.t('dashboard.addEntry')}
			</button>
		</div>
	</div>

	<!-- Timer Hero: the task timer is the one clock only in the entries mode;
	     with the Stempeluhr it lives in the header clock (specs/012 FR-014). -->
	{#if (data.recording?.mode ?? 'entries') === 'entries'}
		<div style="position:relative;margin-bottom:var(--s-6)">
			<div class="timerHero">
				<div>
					<div class="timerHero__top">
						<div class="timerHero__label">
							{#if stopwatch.state === 'running'}
								{i18n.t('stopwatch.status.running')}
							{:else if stopwatch.state === 'paused'}
								{i18n.t('stopwatch.status.paused')}
							{:else}
								{i18n.t('stopwatch.status.ready')}
							{/if}
						</div>
						{#if todayDayHint}
							<div class="timerHero__dayHint timerHero__dayHint--{todayDayHint.tone}" role="status">
								<svg
									width="14"
									height="14"
									viewBox="0 0 24 24"
									fill="none"
									stroke="currentColor"
									stroke-width="2"
									aria-hidden="true"
								>
									<rect x="3" y="4" width="18" height="18" rx="2" ry="2" />
									<line x1="16" y1="2" x2="16" y2="6" />
									<line x1="8" y1="2" x2="8" y2="6" />
									<line x1="3" y1="10" x2="21" y2="10" />
								</svg>
								<span class="timerHero__dayHint-text">{todayDayHint.text}</span>
								<a href={resolve('/(app)/calendar')} class="timerHero__dayHint-link">
									{i18n.t('dashboard.calendarLink')}
								</a>
							</div>
						{/if}
					</div>
					<div class="timerHero__time">
						{heroTime}<span class="ms">.{heroMs}</span>
					</div>
					{#if swProject}
						<div class="timerHero__proj">
							<div class="avatar-box sm" style="background:{swCustomer?.color ?? '#2B6CB0'}">
								{swCustomer?.initials ?? 'AD'}
							</div>
							<span>{swProject.title}</span>
							{#if stopwatch.state === 'idle'}
								<ProjectCombobox
									projects={pickableProjects}
									customers={data.customers}
									value={stopwatch.projectId}
									onSelect={(projectId) => stopwatch.setMeta({ projectId })}
								>
									{#snippet trigger({ props })}
										<button
											{...props}
											type="button"
											class="btn btn--sm"
											style="margin-left:4px;background:rgba(255,255,255,0.12);color:#fff;border:1px solid rgba(255,255,255,0.2);font-size:11px"
										>
											{i18n.t('common.change')}
										</button>
									{/snippet}
								</ProjectCombobox>
							{/if}
						</div>
					{:else}
						<div class="timerHero__proj">
							<ProjectCombobox
								projects={pickableProjects}
								customers={data.customers}
								value={stopwatch.projectId}
								onSelect={(projectId) => stopwatch.setMeta({ projectId })}
							>
								{#snippet trigger({ props })}
									<button
										{...props}
										type="button"
										class="btn btn--sm"
										data-testid="dashboard-pick-project"
										style="background:rgba(255,255,255,0.15);color:#fff;border:1px solid rgba(255,255,255,0.3);font-size:13px"
									>
										<svg
											width="13"
											height="13"
											viewBox="0 0 24 24"
											fill="none"
											stroke="currentColor"
											stroke-width="2"
										>
											<rect x="2" y="7" width="20" height="14" rx="2" /><path d="M16 3l-4-2-4 2" />
										</svg>
										{i18n.t('entry.pickProject')}
									</button>
								{/snippet}
							</ProjectCombobox>
						</div>
					{/if}
					{#if stopwatch.state !== 'idle'}
						<div class="timerHero__details">
							<input
								class="timerHero__desc"
								data-testid="timer-hero-description"
								aria-label={i18n.t('entry.description')}
								placeholder={i18n.t('timer.descPlaceholder')}
								bind:value={heroDescription}
								onfocus={() => (heroDescFocused = true)}
								onblur={saveHeroDescription}
								onkeydown={(e) => {
									if (e.key === 'Enter') e.currentTarget.blur();
									if (e.key === 'Escape') {
										heroDescription = stopwatch.description;
										e.currentTarget.blur();
									}
								}}
								{...noFill()}
							/>
							<button
								type="button"
								class="timerHero__since"
								data-testid="timer-hero-edit"
								onclick={() => openTimerDialog()}
							>
								{i18n.t('timer.since', {
									time: stopwatch.startedAt ? toTimeInput(stopwatch.startedAt) : '—'
								})}
								· {i18n.t('timer.editShort')}
							</button>
						</div>
					{/if}
				</div>
				<div class="timerHero__controls">
					{#if stopwatch.state === 'idle'}
						<div style="display:flex;flex-direction:column;align-items:center;gap:8px">
							<button
								class="timerHero__btn"
								disabled={!swProject}
								onclick={() => swProject && stopwatch.start(swProject.id)}
							>
								<svg width="18" height="18" viewBox="0 0 24 24" fill="currentColor">
									<polygon points="5 3 19 12 5 21 5 3" />
								</svg>
								{i18n.t('stopwatch.startTitle')}
							</button>
							{#if !swProject}
								<span style="font-size:11px;color:rgba(255,255,255,0.45);letter-spacing:0.02em">
									{i18n.t('stopwatch.needProject')}
								</span>
							{/if}
							<button
								type="button"
								class="timerHero__since"
								data-testid="timer-hero-start-with-time"
								onclick={() => openTimerDialog({ projectId: stopwatch.projectId })}
							>
								{i18n.t('timer.startWithTime')}
							</button>
						</div>
					{/if}
					{#if stopwatch.state === 'running'}
						<button class="timerHero__btn secondary" onclick={() => stopwatch.pause()}>
							<svg width="18" height="18" viewBox="0 0 24 24" fill="currentColor">
								<rect x="6" y="4" width="4" height="16" /><rect
									x="14"
									y="4"
									width="4"
									height="16"
								/>
							</svg>
							{i18n.t('stopwatch.pause')}
						</button>
						<button class="timerHero__btn danger" onclick={stopAndSave}>
							<svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor">
								<rect x="3" y="3" width="18" height="18" rx="2" />
							</svg>
							{i18n.t('stopwatch.stopAndBookShort')}
						</button>
					{/if}
					{#if stopwatch.state === 'paused'}
						<button class="timerHero__btn" onclick={() => stopwatch.resume()}>
							<svg width="18" height="18" viewBox="0 0 24 24" fill="currentColor">
								<polygon points="5 3 19 12 5 21 5 3" />
							</svg>
							{i18n.t('stopwatch.resumeTitle')}
						</button>
						<button class="timerHero__btn danger" onclick={stopAndSave}>
							<svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor">
								<rect x="3" y="3" width="18" height="18" rx="2" />
							</svg>
							{i18n.t('stopwatch.stopAndBookShort')}
						</button>
					{/if}
				</div>
			</div>
		</div>
	{/if}

	<!-- KPI grid -->
	<div class="grid-4 grid" style="margin-bottom:var(--s-6)">
		<div class="kpi">
			<div class="kpi__label">{i18n.t('dashboard.title')}</div>
			<div class="kpi__value">
				{i18n.formatHoursShort(todaySecTotal)}<span class="unit">h</span>
			</div>
			<div class="kpi__delta">
				{i18n.t('dashboard.kpi.bookings', { n: data.entries.length })}
			</div>
		</div>
		<div class="kpi">
			<div class="kpi__label">{i18n.t('dashboard.kpi.thisWeek', { n: isoWeek })}</div>
			<div class="kpi__value">{i18n.formatHoursShort(data.weekSec)}<span class="unit">h</span></div>
			<div class="kpi__delta">
				{Math.round((data.weekSec / (40 * 3600)) * 100)}{i18n.t('dashboard.kpi.ofTarget', {
					h: 40
				})}
			</div>
		</div>
		<div class="kpi">
			<div class="kpi__label">{monthLabel}</div>
			<div class="kpi__value">
				{i18n.formatHoursShort(data.monthSec)}<span class="unit">h</span>
			</div>
			<div class="kpi__delta">{i18n.t('dashboard.kpi.month')}</div>
		</div>
		<div class="kpi">
			<div class="kpi__label">{i18n.t('dashboard.kpi.billableToday')}</div>
			<div class="kpi__value">
				{i18n.formatHoursShort(todayBillableSec)}<span class="unit">h</span>
			</div>
			<div class="kpi__delta">
				{todaySecTotal > 0 ? Math.round((todayBillableSec / todaySecTotal) * 100) : 0}{i18n.t(
					'dashboard.kpi.percentBillable'
				)}
			</div>
		</div>
	</div>

	<!-- 2-column layout -->
	<div class="grid-aside grid gap-6">
		<!-- Left: entries list -->
		<div class="col gap-4">
			<div
				style="display:flex;align-items:center;justify-content:space-between;margin-bottom:var(--s-2)"
			>
				<h2 style="font-size:18px;font-weight:700;margin:0">
					{i18n.t('dashboard.section.todayEntries')}
				</h2>
				<span class="eyebrow muted">
					{i18n.t('dashboard.section.entryCount', { n: data.entries.length })}
				</span>
			</div>
			{#if data.entries.length === 0}
				<div class="card" style="text-align:center;padding:var(--s-10);color:var(--slate)">
					{i18n.t('dashboard.noEntries')}
				</div>
			{:else}
				<div class="entries">
					{#each data.entries as entry (entry.id)}
						{const proj = $derived(getProject(entry.projectId))}
						<!-- proj can be missing when an entry points at a deleted project -->
						{const cust = $derived(getCustomer(proj?.customerId ?? null))}
						<EntryContextMenu {entry}>
							{#snippet trigger({ props })}
								<div {...props} class="entry" data-testid="dashboard-entry">
									<div class="entry__time">
										{toTimeInput(entry.startedAt)}<br />
										<span style="color:var(--mute)">{formatHM(entry.durationSec)}</span>
									</div>
									<div class="entry__info">
										<div class="h">{entry.description || proj?.title || '—'}</div>
										<div class="s">
											{#if cust}
												<div
													class="avatar-box sm"
													style="background:{cust.color};width:18px;height:18px;font-size:9px"
												>
													{cust.initials}
												</div>
											{/if}
											<span>{proj?.title ?? '—'}</span>
											{#if !entry.billable}<span class="badge badge--grey">
													{i18n.t('dashboard.badge.internal')}
												</span>{/if}
											<AgentMarker via={entry.agentVia} />
										</div>
									</div>
									<div class="entry__dur">{i18n.formatHoursShort(entry.durationSec)} h</div>
									<div class="entry__actions">
										<button
											class="btn btn--icon btn--sm btn--ghost"
											title={i18n.t('dashboard.resumeTimer')}
											disabled={stopwatch.state !== 'idle'}
											onclick={() =>
												stopwatch.state === 'idle' &&
												stopwatch.start(entry.projectId, {
													activityId: entry.activityId,
													description: entry.description
												})}
										>
											<svg
												width="13"
												height="13"
												viewBox="0 0 24 24"
												fill="currentColor"
												style="color:var(--wine)"
											>
												<polygon points="5 3 19 12 5 21 5 3" />
											</svg>
										</button>
										<AttachmentButton
											count={entry.documentCount ?? 0}
											onclick={() => openDocs(entry)}
										/>
										<button
											class="btn btn--icon btn--sm btn--ghost"
											title={i18n.t('common.edit')}
											onclick={() => openEditModal(entry)}
										>
											<svg
												width="13"
												height="13"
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
										<EntryMenuButton {entry} />
									</div>
								</div>
							{/snippet}
						</EntryContextMenu>
					{/each}
				</div>
			{/if}
		</div>

		<!-- Right column -->
		<div class="col gap-4">
			<!-- Leave (specs/010 phase 4) -->
			<LeaveCard />

			<!-- Project distribution -->
			<div class="card">
				<div class="card__hd">
					<h3 class="card__title">{i18n.t('dashboard.section.distribution')}</h3>
					<span class="eyebrow muted">{i18n.t('dashboard.title')}</span>
				</div>
				{#if projectDist.length === 0}
					<p style="color:var(--slate);font-size:13px">{i18n.t('dashboard.emptyBookings')}</p>
				{:else}
					<div class="col gap-4">
						{#each projectDist as { project, sec } (project.id)}
							{const cust = $derived(getCustomer(project.customerId))}
							{const pct = $derived(todaySecTotal > 0 ? (sec / todaySecTotal) * 100 : 0)}
							<div>
								<div class="row" style="margin-bottom:6px;justify-content:space-between">
									<div class="row gap-2">
										{#if cust}
											<div class="avatar-box sm" style="background:{cust.color}">
												{cust.initials}
											</div>
										{/if}
										<span style="font-size:13px;font-weight:600">{project.title}</span>
									</div>
									<span style="font-family:var(--font-mono);font-size:12px;color:var(--slate)">
										{i18n.formatHoursShort(sec)} h
									</span>
								</div>
								<div class="prog">
									<div class="prog__fill" style="width:{Math.min(pct, 100)}%"></div>
								</div>
							</div>
						{/each}
					</div>
				{/if}
			</div>

			<!-- Quick start -->
			<div class="card">
				<div class="card__hd">
					<h3 class="card__title">{i18n.t('dashboard.section.quickStart')}</h3>
					<span class="eyebrow muted">{i18n.t('dashboard.section.recent')}</span>
				</div>
				<div class="col gap-2">
					{#each recentProjects as proj (proj.id)}
						{const cust = $derived(getCustomer(proj.customerId))}
						<button
							class="btn btn--ghost"
							style="justify-content:flex-start;gap:var(--s-3);height:44px"
							onclick={() => stopwatch.state === 'idle' && stopwatch.start(proj.id)}
						>
							{#if cust}
								<div class="avatar-box sm" style="background:{cust.color}">
									{cust.initials}
								</div>
							{:else}
								<div class="avatar-box sm" style="background:#2B6CB0">AD</div>
							{/if}
							<div style="text-align:left;flex:1;min-width:0">
								<div
									style="font-weight:600;font-size:13px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis"
								>
									{proj.title}
								</div>
								<div style="font-size:11px;color:var(--slate)">
									{cust?.name ?? i18n.t('common.internal')}
								</div>
							</div>
							<svg
								width="14"
								height="14"
								viewBox="0 0 24 24"
								fill="currentColor"
								style="color:var(--wine)"
							>
								<polygon points="5 3 19 12 5 21 5 3" />
							</svg>
						</button>
					{/each}
				</div>
			</div>
		</div>
	</div>
</div>
