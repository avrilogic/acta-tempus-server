<script lang="ts">
	import { resolve } from '$app/paths';
	import './layout.css';
	import { afterNavigate, invalidate } from '$app/navigation';
	import { page } from '$app/state';
	import { setContext } from 'svelte';
	import { appstate } from '#lib/appstate.svelte.js';
	import { stopwatch, connectLive } from '#lib/stopwatch.svelte.js';
	import { frameIsFromAnotherDay, renewFrame } from '#lib/frame.js';
	import { refreshAll } from '#lib/refresh.svelte.js';
	import { i18n, APP_LOCALES, type AppLocale } from '#lib/i18n/index.js';
	import type { TimeEntry } from '#lib/types.js';
	import { toast } from 'svelte-sonner';

	// href already carries the result of resolve() — once at the definition
	// instead of at every place in the markup.
	type NavItem = { id: string; label: string; href: string; count?: () => number };
	type NavSection = { section: string; items: NavItem[] };
	import { currentUser, can } from '#lib/store/user.js';
	import { isPlatformOnly, isSolo } from '#lib/permissions.js';
	import SaveEntryModal from '#lib/components/SaveEntryModal.svelte';
	import TimerDialog from '#lib/components/TimerDialog.svelte';
	import MoveEntryDialog from '#lib/components/entries/MoveEntryDialog.svelte';
	import LeaveDialog from '#lib/components/leave/LeaveDialog.svelte';
	import type { TimerDialogRequest } from '#lib/appstate.svelte.js';
	import QuickSearch from '#lib/components/QuickSearch.svelte';
	import DocumentsPanel from '#lib/components/DocumentsPanel.svelte';
	import ConfirmHost from '#lib/components/ConfirmHost.svelte';
	import UserMenu from '#lib/components/UserMenu.svelte';
	import ReportDialog from '#lib/components/report/ReportDialog.svelte';
	import NotificationBell from '#lib/components/NotificationBell.svelte';
	import { Toaster } from '#lib/components/ui/sonner/index.js';
	import { notificationCenter } from '#lib/notifications.svelte.js';
	import { confirmDialog } from '#lib/confirm.svelte.js';
	import ScreenCapture from '#lib/components/ScreenCapture.svelte';
	import DaySummary from '#lib/components/DaySummary.svelte';
	import HeaderClock from '#lib/components/clock/HeaderClock.svelte';
	import { createEntry, deleteEntry, updateEntry } from '#lib/calls/entries.js';
	import { attendance, initAttendance, startAttendanceTick } from '#lib/attendance.svelte.js';
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import {
		Analytics01Icon,
		Bug01Icon,
		Building02Icon,
		Calendar03Icon,
		Clock01Icon,
		DashboardSquare01Icon,
		File01Icon,
		Folder01Icon,
		Home01Icon,
		Settings01Icon,
		SlidersHorizontalIcon,
		Sun03Icon,
		Tag01Icon,
		UserGroupIcon,
		UserIcon,
		UsersIcon
	} from '@hugeicons/core-free-icons';

	// Icon mapping kept apart from NAV_SECTIONS so the sections stay readable.
	const NAV_ICONS: Record<string, typeof Home01Icon> = {
		dashboard: Home01Icon,
		time: Clock01Icon,
		calendar: Calendar03Icon,
		projects: Folder01Icon,
		customers: Building02Icon,
		'settings/activities': Tag01Icon,
		documents: File01Icon,
		reports: Analytics01Icon,
		team: UserGroupIcon,
		profile: UserIcon,
		settings: Settings01Icon,
		admin: DashboardSquare01Icon,
		'admin/organizations': Building02Icon,
		'admin/users': UsersIcon,
		'admin/holidays': Sun03Icon,
		'admin/agent-reports': Bug01Icon,
		'admin/settings': SlidersHorizontalIcon
	};

	let { data, children } = $props();

	let navOpen = $state(false);
	// "Fehler melden" from the user menu (specs/014 US5).
	let reportOpen = $state(false);

	function closeNav() {
		navOpen = false;
	}

	function toggleNav() {
		navOpen = !navOpen;
	}

	$effect(() => {
		// app.html loads the page again when it never gets here.
		document.documentElement.dataset.started = '';
	});

	$effect(() => {
		if (typeof document === 'undefined') return;
		document.body.classList.toggle('nav-open', navOpen);
		return () => document.body.classList.remove('nav-open');
	});

	$effect(() => {
		void page.url.pathname;
		navOpen = false;
	});

	// Initialise attendance (client side only, after hydration)
	$effect(() => {
		if (data.attendance) initAttendance(data.attendance);
		return startAttendanceTick();
	});

	const isAuthPage = $derived(
		page.url.pathname === '/login' ||
			page.url.pathname === '/register' ||
			page.url.pathname === '/forgot-password' ||
			page.url.pathname === '/connect' ||
			page.url.pathname === '/allow' ||
			page.url.pathname === '/onboarding' ||
			page.url.pathname === '/no-organization' ||
			page.url.pathname.startsWith('/join/') ||
			page.url.pathname.startsWith('/enter/')
	);

	// Timer, attendance, the active organisation and notifications stay in sync
	// with the user's other tabs and devices.
	const userId = $derived(data.currentUser?.id);
	$effect(() => {
		if (!userId) return;
		return connectLive({
			onReload: () => refreshAll(),
			onNotification: () => notificationCenter.refresh(),
			// Another device stopped or switched: entries and today's balance changed.
			onBooked: () => refreshAll()
		});
	});

	// Only with a new answer of the server: in between, the bell counts itself.
	const me = $derived(data.me);
	$effect(() => {
		notificationCenter.setUnread(me?.unreadNotifications ?? 0);
	});

	// What others changed without an event comes behind the page that was opened.
	afterNavigate(async () => {
		// Offline: the frame stays, the page itself says what is wrong.
		if (await renewFrame().catch(() => false)) await invalidate('acta:frame');
	});

	/** A tab left open overnight shows the new day as soon as somebody looks. */
	function newDay() {
		if (!document.hidden && frameIsFromAnotherDay()) void refreshAll();
	}

	// Navigation
	const currentView = $derived(() => {
		const path = page.url.pathname;
		if (path === '/') return 'dashboard';
		if (path === '/admin') return 'admin';
		if (path.startsWith('/admin/')) return path.split('/').slice(1, 3).join('/');
		const seg = path.split('/')[1];
		return seg || 'dashboard';
	});

	// Before the page is drawn: it asks by rights and writes in the language.
	$effect.pre(() => {
		currentUser.set(data.currentUser ?? null);
	});

	$effect.pre(() => {
		const loc = (data.locale ?? 'de') as AppLocale;
		if (APP_LOCALES.includes(loc)) i18n.setLocale(loc);
		document.documentElement.lang = loc;
	});

	const platformOnly = $derived($currentUser ? isPlatformOnly($currentUser) : false);

	const NAV_SECTIONS = $derived(() => {
		void i18n.locale;
		if (!$currentUser) return [];

		const adminSection: NavSection = {
			section: i18n.t('nav.section.admin'),
			items: [
				{ id: 'admin', label: i18n.t('nav.admin'), href: resolve('/(app)/admin') },
				{
					id: 'admin/organizations',
					label: i18n.t('nav.adminOrgs'),
					href: resolve('/(app)/admin/organizations')
				},
				{ id: 'admin/users', label: i18n.t('nav.adminUsers'), href: resolve('/(app)/admin/users') },
				{
					id: 'admin/holidays',
					label: i18n.t('nav.adminHolidays'),
					href: resolve('/(app)/admin/holidays')
				},
				{
					id: 'admin/agent-reports',
					label: i18n.t('nav.adminAgentReports'),
					href: resolve('/(app)/admin/agent-reports'),
					// The bell is missing without an organisation: the count shows new reports (specs/014).
					count: () => data.openAgentReports ?? 0
				},
				{
					id: 'admin/settings',
					label: i18n.t('nav.adminSettings'),
					href: resolve('/(app)/admin/settings')
				}
			]
		};
		// A platform admin without an organisation sees only the admin area; with an
		// organisation they get the app plus the admin section (docu/feat/multi-role).
		if (platformOnly) return [adminSection];

		const solo = isSolo($currentUser);

		const verwaltenItems = [
			{ id: 'projects', label: i18n.t('nav.projects'), href: resolve('/(app)/projects') },
			{ id: 'customers', label: i18n.t('nav.customers'), href: resolve('/(app)/customers') },
			{ id: 'documents', label: i18n.t('nav.documents'), href: resolve('/(app)/documents') },
			{ id: 'reports', label: i18n.t('nav.reports'), href: resolve('/(app)/reports') },
			...(!solo ? [{ id: 'team', label: i18n.t('nav.team'), href: resolve('/(app)/team') }] : [])
		];

		const sections = [
			{
				section: i18n.t('nav.section.work'),
				items: [
					{ id: 'dashboard', label: i18n.t('nav.today'), href: resolve('/(app)') },
					{ id: 'time', label: i18n.t('nav.time'), href: resolve('/(app)/time') },
					{ id: 'calendar', label: i18n.t('nav.calendar'), href: resolve('/(app)/calendar') }
				]
			},
			{ section: i18n.t('nav.section.manage'), items: verwaltenItems }
		] as NavSection[];

		// Organisation settings for org admins (solo: their workspace); the
		// account's own pages live in the user menu (docu/feat/collaboration S1).
		if ($can('settings:read')) {
			sections.push({
				section: i18n.t('nav.section.organization'),
				items: [
					{
						id: 'settings',
						label: solo ? i18n.t('nav.workspaceSettings') : i18n.t('nav.orgSettings'),
						href: resolve('/(app)/settings')
					}
				]
			});
		}
		if ($can('admin:access')) sections.push(adminSection);
		return sections;
	});

	const pageMeta = $derived.by(() => {
		void i18n.locale;
		return {
			dashboard: { title: i18n.t('dashboard.title'), crumb: i18n.t('crumb.today') },
			time: { title: i18n.t('time.title'), crumb: i18n.t('crumb.time') },
			projects: { title: i18n.t('projects.title'), crumb: i18n.t('crumb.projects') },
			customers: { title: i18n.t('customers.title'), crumb: i18n.t('crumb.customers') },
			reports: { title: i18n.t('reports.title'), crumb: i18n.t('crumb.reports') },
			team: {
				title: i18n.t('team.title'),
				crumb:
					data.currentUser && isSolo(data.currentUser)
						? i18n.t('team.title')
						: (data.organization?.name ?? i18n.t('team.title'))
			},
			documents: { title: i18n.t('documents.title'), crumb: i18n.t('crumb.documents') },
			attendance: { title: i18n.t('attendance.title'), crumb: i18n.t('crumb.attendance') },
			calendar: { title: i18n.t('calendar.title'), crumb: i18n.t('crumb.calendar') },
			leave: { title: i18n.t('leave.certificate.title'), crumb: i18n.t('crumb.calendar') },
			settings: {
				title:
					data.currentUser && isSolo(data.currentUser)
						? i18n.t('nav.workspaceSettings')
						: i18n.t('nav.orgSettings'),
				crumb: data.organization?.name ?? i18n.t('crumb.settings')
			},
			profile: { title: i18n.t('account.title'), crumb: i18n.t('crumb.profile') },
			notifications: { title: i18n.t('common.notifications'), crumb: i18n.t('crumb.profile') },
			changelog: { title: i18n.t('changelog.title'), crumb: i18n.t('crumb.profile') },
			admin: { title: i18n.t('nav.section.admin'), crumb: i18n.t('crumb.admin') },
			'admin/organizations': { title: i18n.t('nav.adminOrgs'), crumb: 'Admin' },
			'admin/users': { title: i18n.t('nav.adminUsers'), crumb: 'Admin' },
			'admin/holidays': { title: i18n.t('nav.adminHolidays'), crumb: 'Admin' },
			'admin/agent-reports': { title: i18n.t('nav.adminAgentReports'), crumb: 'Admin' },
			'admin/settings': { title: i18n.t('nav.adminSettings'), crumb: 'Admin' }
		} as Record<string, { title: string; crumb: string }>;
	});

	const meta = $derived(pageMeta[currentView()] ?? { title: currentView(), crumb: '' });

	/** The one clock of the header and the source of today's balance (specs/012). */
	const recordingMode = $derived(data.recording?.mode ?? 'entries');
	/** Stempeluhr: a task after a break starts no earlier than the last clock-in (specs/012). */
	const latestClockIn = $derived(
		attendance.records.reduce<number | null>(
			(max, r) => (max === null || r.clockedIn > max ? r.clockedIn : max),
			null
		)
	);

	let quickSearchOpen = $state(false);

	/** Stopping books the time right away; the dialog edits (or discards) that entry. */
	async function handleStopAndSave() {
		if (stopwatch.state === 'idle') return;
		const booked = await stopwatch.stop();
		if (!booked) return;
		const { entry, entries } = booked;
		await refreshAll();
		// A paused timer books one entry per segment (specs/012 R2); the dialog edits the last.
		if (entries.length > 1) toast.info(i18n.t('timer.bookedSeveral', { n: entries.length }));
		appstate.saveModal = {
			entryId: entry.id,
			projectId: entry.projectId,
			activityId: entry.activityId,
			durationMs: entry.durationSec * 1000,
			startedAt: entry.startedAt,
			description: entry.description,
			billable: entry.billable,
			fromTimer: true
		};
	}

	async function handleSaveEntry(formData: {
		entryId?: string;
		projectId: string;
		activityId: string | null;
		durationSec: number;
		startedAt: number;
		description: string;
		billable: boolean;
	}) {
		const { entryId, ...entry } = formData;
		if (entryId) await updateEntry(entryId, entry);
		const id = entryId ?? (await createEntry(entry));

		// Pages that load entries through browserQuery (calendar, …) reload too.
		await refreshAll();
		// The dialog closes itself once its attachments are uploaded.
		return id;
	}

	async function handleDeleteEntry(id: string) {
		await deleteEntry(id);
		await refreshAll();
	}

	function handleOpenEditModal(entry: TimeEntry, opts: { history?: boolean } = {}) {
		appstate.saveModal = {
			entryId: entry.id,
			projectId: entry.projectId,
			activityId: entry.activityId,
			durationMs: entry.durationSec * 1000,
			startedAt: entry.startedAt,
			description: entry.description,
			billable: entry.billable,
			agentVia: entry.agentVia ?? null,
			showHistory: opts.history ?? false
		};
	}

	setContext('deleteEntry', handleDeleteEntry);
	setContext('openEditModal', handleOpenEditModal);
	setContext('stopAndSave', handleStopAndSave);
	setContext('openNewEntryModal', (projectId?: string, startedAt?: number) => {
		appstate.saveModal = {
			projectId: projectId ?? null,
			activityId: null,
			durationMs: 0,
			startedAt: startedAt ?? Date.now(),
			description: ''
		};
	});
	/** Start the timer with a start time, or edit the running one (specs/008). */
	function openTimerDialog(request?: Partial<TimerDialogRequest>) {
		appstate.timerDialog = {
			mode: stopwatch.state === 'idle' ? 'start' : 'edit',
			...request
		};
	}
	setContext('openTimerDialog', openTimerDialog);
	setContext('openDocs', (entry: TimeEntry) => {
		appstate.docsEntry = entry;
	});
</script>

<svelte:document onvisibilitychange={newDay} />

{#if isAuthPage}
	{@render children()}
{:else}
	<div
		class="app{platformOnly ? ' app--no-topbar' : ''}{navOpen ? ' app--nav-open' : ''}"
		style="--wine:{data.organization?.primaryColor ?? '#2B6CB0'};--teal:{data.organization
			?.secondaryColor ?? '#3D5A73'};--color-primary:{data.organization?.primaryColor ??
			'#2B6CB0'};--color-ring:{data.organization?.primaryColor ?? '#2B6CB0'}"
	>
		<button
			type="button"
			class={['nav-backdrop', { 'nav-backdrop--visible': navOpen }]}
			aria-label={i18n.t('layout.closeNav')}
			onclick={closeNav}
			tabindex={navOpen ? 0 : -1}
		></button>

		<!-- SIDEBAR -->
		<aside class="sidebar">
			<div class="sidebar__brand">
				{#if data.organization?.logoPath}
					<img src="/api/org/logo" alt={data.organization.name} class="sidebar__logo" />
				{:else}
					<img src="/favicon.svg" alt="" class="sidebar__mark" width="36" height="36" />
					<div class="product">
						<span class="name">{i18n.t('app.name')}</span>
						<span class="sub">{i18n.t('app.tagline')}</span>
					</div>
				{/if}
			</div>

			{#each NAV_SECTIONS() as section (section.section)}
				<div class="nav">
					<div class="nav__section">{section.section}</div>
					{#each section.items as item (item.id)}
						<!-- item.href already carries the result of resolve(), see NAV_SECTIONS -->
						<!-- eslint-disable svelte/no-navigation-without-resolve -->
						<a
							href={item.href}
							class="nav__item{currentView() === item.id ? ' active' : ''}"
							onclick={closeNav}
						>
							{#if NAV_ICONS[item.id]}
								<HugeiconsIcon
									icon={NAV_ICONS[item.id]}
									size={18}
									strokeWidth={1.75}
									class="nav__item-icon"
								/>
							{/if}
							<span>{item.label}</span>
							{#if item.count && item.count() > 0}
								<span class="count" data-testid="nav-count-{item.id}">{item.count()}</span>
							{/if}
						</a>
						<!-- eslint-enable svelte/no-navigation-without-resolve -->
						{#if item.id === 'time' && $currentUser && !platformOnly}
							<DaySummary active={currentView() === 'attendance'} />
						{/if}
					{/each}
				</div>
			{/each}

			{#if $currentUser && data.currentUser}
				<div class="nav__user">
					<UserMenu
						user={data.currentUser}
						memberships={data.memberships ?? []}
						onNavigate={closeNav}
						onReport={data.personReportsEnabled ? () => (reportOpen = true) : undefined}
					/>
				</div>
			{/if}
		</aside>

		<!-- TOPBAR -->
		{#if platformOnly}
			<button
				type="button"
				class="topbar__menu topbar__menu--fab"
				aria-label={i18n.t('layout.openMenu')}
				aria-expanded={navOpen}
				onclick={toggleNav}
			>
				<svg
					width="18"
					height="18"
					viewBox="0 0 24 24"
					fill="none"
					stroke="currentColor"
					stroke-width="2"
				>
					<line x1="3" y1="6" x2="21" y2="6" /><line x1="3" y1="12" x2="21" y2="12" /><line
						x1="3"
						y1="18"
						x2="21"
						y2="18"
					/>
				</svg>
			</button>
		{/if}

		{#if $currentUser && !platformOnly}
			<div class="topbar">
				<button
					type="button"
					class="topbar__menu btn btn--icon btn--ghost"
					aria-label={i18n.t('layout.openMenu')}
					aria-expanded={navOpen}
					onclick={toggleNav}
				>
					<svg
						width="18"
						height="18"
						viewBox="0 0 24 24"
						fill="none"
						stroke="currentColor"
						stroke-width="2"
					>
						<line x1="3" y1="6" x2="21" y2="6" /><line x1="3" y1="12" x2="21" y2="12" /><line
							x1="3"
							y1="18"
							x2="21"
							y2="18"
						/>
					</svg>
				</button>
				<div class="topbar__title">
					{#if meta.crumb}<span class="crumb">{meta.crumb}</span>{/if}
					{meta.title}
				</div>
				<div class="topbar__spacer"></div>

				<QuickSearch
					bind:open={quickSearchOpen}
					projects={data.projects}
					customers={data.customers}
					orgName={data.organization?.name ?? i18n.t('common.internal')}
					onNewEntry={(projectId) => {
						appstate.saveModal = {
							projectId: projectId ?? null,
							activityId: null,
							durationMs: 0,
							startedAt: Date.now(),
							description: ''
						};
					}}
				/>

				<!-- The one clock: task timer or Stempeluhr (specs/012) -->
				<HeaderClock
					mode={recordingMode}
					projects={data.projects}
					customers={data.customers}
					organizationName={data.organization?.name ?? i18n.t('common.internal')}
					entries={data.recentEntries}
					userId={data.currentUser?.id}
					onEdit={() => openTimerDialog()}
					onStart={() => openTimerDialog({ mode: 'start' })}
					onSwitchDetails={(projectId) => openTimerDialog({ mode: 'switch', projectId })}
					onStop={handleStopAndSave}
				/>

				{#if data.organization?.screenshotsEnabled}
					<ScreenCapture />
				{/if}

				<NotificationBell activeOrgId={data.currentUser?.orgId ?? null} />
			</div>
		{/if}

		<!-- MAIN -->
		<main class="main">
			{@render children()}
		</main>
	</div>

	<!-- SAVE ENTRY MODAL -->
	{#if appstate.saveModal}
		<SaveEntryModal
			modal={appstate.saveModal}
			projects={data.projects}
			customers={data.customers}
			activities={data.activities}
			onSave={handleSaveEntry}
			onClose={() => {
				appstate.saveModal = null;
			}}
			onDiscard={async () => {
				const modal = appstate.saveModal;
				const id = modal?.entryId;
				// New draft: just close. A saved entry (also a just-stopped timer)
				// is deleted — after asking.
				if (id) {
					const ok = await confirmDialog(
						modal?.fromTimer
							? {
									title: i18n.t('entry.confirm.discardTimer'),
									description: i18n.t('entry.confirm.discardTimerBody'),
									confirmLabel: i18n.t('common.discard')
								}
							: {
									title: i18n.t('entry.confirm.delete'),
									description: i18n.t('entry.confirm.deleteBody')
								}
					);
					if (!ok) return;
				}
				appstate.saveModal = null;
				if (id) await handleDeleteEntry(id);
			}}
		/>
	{/if}

	<!-- TIMER DIALOG (start with a start time / edit the running timer) -->
	{#if appstate.timerDialog}
		<TimerDialog
			request={appstate.timerDialog}
			projects={data.projects}
			customers={data.customers}
			activities={data.activities}
			entries={data.recentEntries}
			userId={data.currentUser?.id}
			internalLabel={data.organization?.name ?? i18n.t('common.internal')}
			notBefore={recordingMode === 'clock' ? latestClockIn : null}
			onClose={() => {
				appstate.timerDialog = null;
			}}
			onStopAndSave={handleStopAndSave}
		/>
	{/if}

	<!-- MOVE ENTRY ("pick a date…" in the entry menu) -->
	{#if appstate.moveEntry}
		<MoveEntryDialog
			entry={appstate.moveEntry}
			onClose={() => {
				appstate.moveEntry = null;
			}}
		/>
	{/if}

	<!-- LEAVE (specs/010 US3) -->
	{#if appstate.leaveDialog}
		<LeaveDialog
			request={appstate.leaveDialog}
			onClose={() => {
				appstate.leaveDialog = null;
			}}
		/>
	{/if}

	<!-- DOCUMENTS PANEL -->
	{#if appstate.docsEntry}
		<DocumentsPanel
			entry={appstate.docsEntry}
			onClose={() => {
				appstate.docsEntry = null;
			}}
		/>
	{/if}
{/if}

{#if data.personReportsEnabled}
	<ReportDialog bind:open={reportOpen} />
{/if}

<ConfirmHost />
<Toaster position="bottom-right" richColors closeButton />
