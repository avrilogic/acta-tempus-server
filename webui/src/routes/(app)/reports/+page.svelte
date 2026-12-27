<script lang="ts">
	import { resolve } from '$app/paths';
	import { errorText } from '#lib/api.js';
	import AppDialog from '#lib/components/AppDialog.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { DateRangeInput } from '#lib/components/datetime/index.js';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import { summarize, type SummaryRow } from '#lib/calls/entries.js';
	import { shiftDays, toDateInput } from '#lib/datetime.js';
	import type { Project, User } from '#lib/types.js';
	import { can } from '#lib/permissions.js';
	import { browserQuery } from '#lib/refresh.svelte.js';
	import { i18n } from '#lib/i18n/index.js';

	let { data } = $props();

	type Period = 'week' | 'month' | 'quarter' | 'year' | 'all';
	type Tab = 'members' | 'projects' | 'customers' | 'activities';

	let period = $state<Period>('month');
	let activeTab = $state<Tab>('members');

	/** First and last day; `null`: everything. */
	function getRange(p: Period): { from: Date; to: Date } | null {
		const now = new Date();
		const [y, m, d] = [now.getFullYear(), now.getMonth(), now.getDate()];
		if (p === 'week') {
			const monday = d - ((now.getDay() + 6) % 7);
			return { from: new Date(y, m, monday), to: new Date(y, m, monday + 6) };
		}
		if (p === 'month') return { from: new Date(y, m, 1), to: new Date(y, m + 1, 0) };
		if (p === 'quarter') {
			const first = m - (m % 3);
			return { from: new Date(y, first, 1), to: new Date(y, first + 3, 0) };
		}
		if (p === 'year') return { from: new Date(y, 0, 1), to: new Date(y, 11, 31) };
		return null;
	}

	const range = $derived(getRange(period));

	/** One row per person, project and activity; every tab adds up what it needs. */
	const summary = $derived(
		await browserQuery(async () => {
			const [from, to] = [range?.from, range ? shiftDays(+range.to, 1) : undefined];
			try {
				const { rows } = await summarize({ by: ['person', 'project', 'activity'], from, to });
				return { rows, error: '' };
			} catch (err) {
				return { rows: [], error: errorText(err) };
			}
		})
	);

	function sumOf(match: (row: SummaryRow) => boolean) {
		const sum = { sec: 0, bSec: 0, count: 0 };
		for (const row of summary.rows) {
			if (!match(row)) continue;
			sum.sec += row.durationSec;
			sum.bSec += row.billableSec;
			sum.count += row.count;
		}
		return sum;
	}

	const percent = (part: number, whole: number) =>
		whole > 0 ? Math.round((part / whole) * 100) : 0;

	/** Only what has bookings, the most hours first. */
	const ranked = <T extends { sec: number }>(rows: T[]) =>
		rows.filter((r) => r.sec > 0).sort((a, b) => b.sec - a.sec);

	const total = $derived(sumOf(() => true));
	const billablePct = $derived(percent(total.bSec, total.sec));

	const fmtH = (sec: number) => i18n.formatNumber(sec / 3600, 1);

	function fmtHM(sec: number) {
		const h = Math.floor(sec / 3600);
		const m = Math.floor((sec % 3600) / 60);
		return `${h}:${String(m).padStart(2, '0')} h`;
	}

	const memberRows = $derived(
		ranked(
			data.users.map((user) => {
				const sum = sumOf((r) => r.userId === user.id);
				return { user, ...sum, pct: percent(sum.bSec, sum.sec) };
			})
		)
	);

	const projectRows = $derived(
		ranked(
			data.projects.map((project) => {
				const sum = sumOf((r) => r.projectId === project.id);
				const customer = data.customers.find((c) => c.id === project.customerId) ?? null;
				const budgetPct =
					project.budgetHours > 0
						? Math.min(percent(sum.sec / 3600, project.budgetHours), 999)
						: null;
				return { project, customer, ...sum, budgetPct };
			})
		)
	);

	const customerRows = $derived(
		ranked(
			data.customers.map((customer) => {
				const ids = data.projects.filter((p) => p.customerId === customer.id).map((p) => p.id);
				const sum = sumOf((r) => r.projectId !== null && ids.includes(r.projectId));
				return { customer, ...sum, projects: ids.length, pct: percent(sum.bSec, sum.sec) };
			})
		)
	);

	const activityRows = $derived.by(() => {
		const rows = ranked(
			data.activities.map((activity) => ({
				activity,
				...sumOf((r) => r.activityId === activity.id)
			}))
		);
		const none = sumOf((r) => r.activityId === null);
		if (none.count > 0) {
			const name = i18n.t('reports.activity.none');
			rows.push({ activity: { id: '', name, color: 'var(--line)', icon: null }, ...none });
		}
		return rows.map((r) => ({ ...r, pct: percent(r.sec, total.sec) }));
	});

	const PERIODS = $derived([
		{ key: 'week' as Period, label: i18n.t('reports.period.thisWeek') },
		{ key: 'month' as Period, label: i18n.t('reports.period.thisMonth') },
		{ key: 'quarter' as Period, label: i18n.t('reports.period.thisQuarter') },
		{ key: 'year' as Period, label: i18n.t('reports.period.thisYear') },
		{ key: 'all' as Period, label: i18n.t('reports.period.all') }
	]);

	const TABS = $derived([
		{ key: 'members' as Tab, label: i18n.t('reports.tab.members') },
		{ key: 'projects' as Tab, label: i18n.t('reports.tab.projects') },
		{ key: 'customers' as Tab, label: i18n.t('reports.tab.customers') },
		{ key: 'activities' as Tab, label: i18n.t('reports.tab.activities') }
	]);

	const canExportUser = (userId: string) => {
		if (!data.currentUser) return false;
		return can(data.currentUser, 'entries:read:all') || data.currentUser.id === userId;
	};

	const canExportProject = $derived(
		data.currentUser ? can(data.currentUser, 'export:kostenkontrolle') : false
	);

	let exportUser = $state<User | null>(null);
	let exportProject = $state<Project | null>(null);
	let exportFrom = $state('');
	let exportTo = $state('');
	let exportBusy = $state(false);
	let exportError = $state('');

	function defaultExportRange() {
		const { from, to } = range ?? getRange('month')!;
		exportFrom = toDateInput(+from);
		exportTo = toDateInput(+to);
	}

	function openExport(user: User) {
		exportUser = user;
		exportProject = null;
		exportError = '';
		defaultExportRange();
	}

	function openProjectExport(project: Project) {
		exportProject = project;
		exportUser = null;
		exportError = '';
		defaultExportRange();
	}

	function closeExportModal() {
		exportUser = null;
		exportProject = null;
		exportError = '';
	}

	async function downloadExport() {
		if (!exportFrom || !exportTo) return;
		if (!exportUser && !exportProject) return;

		exportBusy = true;
		exportError = '';
		try {
			const params = new URLSearchParams({ from: exportFrom, to: exportTo });
			let url: string;
			let fallbackName: string;

			if (exportUser) {
				params.set('userId', exportUser.id);
				url = `/api/export/timesheet?${params}`;
				fallbackName = `Rechnungsstellung_${exportFrom}_${exportTo}.xlsx`;
			} else {
				params.set('projectId', exportProject!.id);
				url = `/api/export/kostenkontrolle?${params}`;
				fallbackName = `Kostenkontrolle_${exportFrom}_${exportTo}.xlsx`;
			}

			const res = await fetch(url);
			if (!res.ok) {
				exportError =
					res.status === 400
						? i18n.t('reports.export.invalidRange')
						: i18n.t('reports.export.failed');
				return;
			}

			const blob = await res.blob();
			const disposition = res.headers.get('Content-Disposition') ?? '';
			const match = disposition.match(/filename="([^"]+)"/);
			const filename = match?.[1] ?? fallbackName;
			const blobUrl = URL.createObjectURL(blob);
			const a = document.createElement('a');
			a.href = blobUrl;
			a.download = filename;
			a.click();
			URL.revokeObjectURL(blobUrl);
			closeExportModal();
		} catch {
			exportError = i18n.t('reports.export.failed');
		} finally {
			exportBusy = false;
		}
	}
</script>

<div class="page">
	<div class="page__header">
		<div>
			<h1 class="page__title">
				{i18n.t('reports.title')}
			</h1>
			<p class="page__sub">{data.organization?.name ?? ''}</p>
		</div>
	</div>

	<!-- Period picker -->
	<div
		style="display:flex;gap:4px;margin-bottom:var(--s-6);background:var(--paper-2);border-radius:var(--r-3);padding:3px;width:fit-content;border:1px solid var(--line)"
	>
		{#each PERIODS as p (p.key)}
			<button
				class="btn btn--sm"
				style="border-radius:var(--r-2);{$state.eager(period) === p.key
					? 'background:var(--white);box-shadow:var(--shadow-xs);font-weight:700;color:var(--ink)'
					: 'background:transparent;color:var(--slate)'}"
				onclick={() => (period = p.key)}
			>
				{p.label}
			</button>
		{/each}
	</div>

	{#if summary.error}
		<div class="alert alert--danger" role="alert">
			{i18n.t('attendance.error.load', { message: summary.error })}
		</div>
	{/if}

	<!-- KPI tiles -->
	<div class="grid-4 grid" style="margin-bottom:var(--s-6)">
		<div class="kpi">
			<div class="kpi__label">{i18n.t('reports.kpi.trackedTime')}</div>
			<div class="kpi__value">{fmtH(total.sec)}<span class="unit">h</span></div>
			<div class="kpi__delta">{i18n.t('reports.kpi.bookings', { n: total.count })}</div>
		</div>
		<div class="kpi">
			<div class="kpi__label">{i18n.t('reports.kpi.billable')}</div>
			<div class="kpi__value">{fmtH(total.bSec)}<span class="unit">h</span></div>
			<div class="kpi__delta">{i18n.t('reports.kpi.percentOfEffort', { n: billablePct })}</div>
		</div>
		<div class="kpi">
			<div class="kpi__label">{i18n.t('reports.kpi.internal')}</div>
			<div class="kpi__value">{fmtH(total.sec - total.bSec)}<span class="unit">h</span></div>
			<div class="kpi__delta">
				{i18n.t('reports.kpi.percentOfEffort', { n: 100 - billablePct })}
			</div>
		</div>
		<div class="kpi">
			<div class="kpi__label">{i18n.t('reports.kpi.activeMembers')}</div>
			<div class="kpi__value">{memberRows.length}</div>
			<div class="kpi__delta">{i18n.t('reports.kpi.ofTotalMembers', { n: data.users.length })}</div>
		</div>
	</div>

	<!-- Tabs -->
	<div style="display:flex;gap:0;border-bottom:2px solid var(--line);margin-bottom:var(--s-6)">
		{#each TABS as t (t.key)}
			<button
				class="btn btn--text"
				style="border-radius:0;padding:var(--s-3) var(--s-4);font-size:13px;font-weight:{activeTab ===
				t.key
					? 700
					: 400};color:{activeTab === t.key
					? 'var(--wine)'
					: 'var(--slate)'};border-bottom:{activeTab === t.key
					? '2px solid var(--wine)'
					: '2px solid transparent'};margin-bottom:-2px"
				onclick={() => (activeTab = t.key)}
			>
				{t.label}
			</button>
		{/each}
	</div>

	<!-- Tab: employees -->
	{#if activeTab === 'members'}
		{#if memberRows.length === 0}
			<div class="card" style="text-align:center;padding:var(--s-10);color:var(--slate)">
				{i18n.t('reports.empty.noBookings')}
			</div>
		{:else}
			<div class="card" style="padding:0">
				<table class="tbl">
					<thead>
						<tr>
							<th>{i18n.t('reports.tab.members')}</th>
							<th style="text-align:right">{i18n.t('reports.col.hours')}</th>
							<th style="text-align:right">{i18n.t('reports.col.billable')}</th>
							<th style="text-align:right">{i18n.t('reports.col.quote')}</th>
							<th style="text-align:right">{i18n.t('reports.col.bookings')}</th>
							<th style="width:160px">{i18n.t('reports.col.share')}</th>
							<th style="width:100px"></th>
						</tr>
					</thead>
					<tbody>
						{#each memberRows as r (r.user.id)}
							<tr>
								<td>
									<div style="display:flex;align-items:center;gap:8px">
										<div
											class="avatar-box sm"
											style="background:{r.user
												.color};width:24px;height:24px;font-size:10px;flex-shrink:0"
										>
											{r.user.initials}
										</div>
										<div>
											<div style="font-weight:600;font-size:13px">
												{r.user.firstName}
												{r.user.lastName}
											</div>
											<div style="font-size:11px;color:var(--slate)">{r.user.jobTitle}</div>
										</div>
									</div>
								</td>
								<td style="text-align:right;font-family:var(--font-mono);font-size:13px">
									{fmtHM(r.sec)}
								</td>
								<td style="text-align:right;font-family:var(--font-mono);font-size:13px">
									{fmtHM(r.bSec)}
								</td>
								<td style="text-align:right">
									<span
										class="badge {r.pct >= 80
											? 'badge--green'
											: r.pct >= 50
												? 'badge--gold'
												: 'badge--grey'}"
									>
										{r.pct}%
									</span>
								</td>
								<td style="text-align:right;color:var(--slate);font-size:13px">{r.count}</td>
								<td>
									<div class="prog">
										<div class="prog__fill ok" style="width:{percent(r.sec, total.sec)}%"></div>
									</div>
									<span style="font-size:11px;color:var(--slate)">
										{percent(r.sec, total.sec)}%
									</span>
								</td>
								<td style="text-align:right">
									{#if canExportUser(r.user.id)}
										<Button variant="outline" size="sm" onclick={() => openExport(r.user)}>
											{i18n.t('reports.export')}
										</Button>
									{/if}
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		{/if}
	{/if}

	<!-- Tab: projects -->
	{#if activeTab === 'projects'}
		{#if projectRows.length === 0}
			<div class="card" style="text-align:center;padding:var(--s-10);color:var(--slate)">
				{i18n.t('reports.empty.noBookings')}
			</div>
		{:else}
			<div class="card" style="padding:0">
				<table class="tbl">
					<thead>
						<tr>
							<th>{i18n.t('entry.project')}</th>
							<th style="text-align:right">{i18n.t('reports.col.hours')}</th>
							<th style="text-align:right">{i18n.t('reports.col.billable')}</th>
							<th style="text-align:right">{i18n.t('reports.col.budget')}</th>
							<th style="text-align:right">{i18n.t('reports.col.bookings')}</th>
							{#if canExportProject}
								<th style="width:100px"></th>
							{/if}
						</tr>
					</thead>
					<tbody>
						{#each projectRows as r (r.project.id)}
							<tr>
								<td>
									<div style="display:flex;align-items:center;gap:8px">
										{#if r.customer}
											<div
												class="avatar-box sm"
												style="background:{r.customer
													.color};width:24px;height:24px;font-size:10px;flex-shrink:0"
											>
												{r.customer.initials}
											</div>
										{/if}
										<div>
											<div style="font-weight:600;font-size:13px">
												<a
													href={resolve('/(app)/projects/[id]', { id: r.project.id })}
													style="color:var(--ink);text-decoration:none"
												>
													{r.project.title}
												</a>
											</div>
											<div style="font-size:11px;color:var(--slate)">
												{r.customer?.name ?? i18n.t('projects.status.internal')}
											</div>
										</div>
									</div>
								</td>
								<td style="text-align:right;font-family:var(--font-mono);font-size:13px">
									{fmtHM(r.sec)}
								</td>
								<td style="text-align:right;font-family:var(--font-mono);font-size:13px">
									{fmtHM(r.bSec)}
								</td>
								<td style="text-align:right">
									{#if r.budgetPct !== null}
										<span
											class="badge {r.budgetPct >= 100
												? 'badge--red'
												: r.budgetPct >= 80
													? 'badge--gold'
													: 'badge--grey'}"
										>
											{r.budgetPct}%
										</span>
									{:else}
										<span style="color:var(--mute);font-size:12px">—</span>
									{/if}
								</td>
								<td style="text-align:right;color:var(--slate);font-size:13px">{r.count}</td>
								{#if canExportProject}
									<td style="text-align:right">
										<Button
											variant="outline"
											size="sm"
											onclick={() => openProjectExport(r.project)}
										>
											{i18n.t('reports.export')}
										</Button>
									</td>
								{/if}
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		{/if}
	{/if}

	<!-- Tab: customers -->
	{#if activeTab === 'customers'}
		{#if customerRows.length === 0}
			<div class="card" style="text-align:center;padding:var(--s-10);color:var(--slate)">
				{i18n.t('reports.empty.noBookings')}
			</div>
		{:else}
			<div class="card" style="padding:0">
				<table class="tbl">
					<thead>
						<tr>
							<th>{i18n.t('projects.customer')}</th>
							<th style="text-align:right">{i18n.t('reports.col.hoursTotal')}</th>
							<th style="text-align:right">{i18n.t('reports.col.billable')}</th>
							<th style="text-align:right">{i18n.t('reports.col.quote')}</th>
							<th style="text-align:right">{i18n.t('reports.col.bookings')}</th>
						</tr>
					</thead>
					<tbody>
						{#each customerRows as r (r.customer.id)}
							<tr>
								<td>
									<div style="display:flex;align-items:center;gap:8px">
										<div
											class="avatar-box sm"
											style="background:{r.customer
												.color};width:24px;height:24px;font-size:10px;flex-shrink:0"
										>
											{r.customer.initials}
										</div>
										<div>
											<div style="font-weight:600;font-size:13px">{r.customer.name}</div>
											<div style="font-size:11px;color:var(--slate)">
												{r.customer.city} · {i18n.t(
													r.projects === 1 ? 'projects.countOne' : 'projects.countMany',
													{ n: r.projects }
												)}
											</div>
										</div>
									</div>
								</td>
								<td style="text-align:right;font-family:var(--font-mono);font-size:13px">
									{fmtHM(r.sec)}
								</td>
								<td style="text-align:right;font-family:var(--font-mono);font-size:13px">
									{fmtHM(r.bSec)}
								</td>
								<td style="text-align:right">
									<span
										class="badge {r.pct >= 80
											? 'badge--green'
											: r.pct >= 50
												? 'badge--gold'
												: 'badge--grey'}"
									>
										{r.pct}%
									</span>
								</td>
								<td style="text-align:right;color:var(--slate);font-size:13px">{r.count}</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		{/if}
	{/if}

	<!-- Tab: activities -->
	{#if activeTab === 'activities'}
		{#if activityRows.length === 0}
			<div class="card" style="text-align:center;padding:var(--s-10);color:var(--slate)">
				{i18n.t('reports.empty.noBookings')}
			</div>
		{:else}
			<div class="card" style="padding:0">
				<table class="tbl">
					<thead>
						<tr>
							<th>{i18n.t('entry.activity')}</th>
							<th style="text-align:right">{i18n.t('reports.col.hours')}</th>
							<th style="text-align:right">{i18n.t('reports.col.bookings')}</th>
							<th style="width:200px">{i18n.t('reports.col.share')}</th>
						</tr>
					</thead>
					<tbody>
						{#each activityRows as r (r.activity.id)}
							<tr>
								<td>
									<div style="display:flex;align-items:center;gap:8px">
										<div
											style="width:10px;height:10px;border-radius:50%;background:{r.activity
												.color};flex-shrink:0"
										></div>
										<span style="font-weight:600;font-size:13px">{r.activity.name}</span>
									</div>
								</td>
								<td style="text-align:right;font-family:var(--font-mono);font-size:13px">
									{fmtHM(r.sec)}
								</td>
								<td style="text-align:right;color:var(--slate);font-size:13px">{r.count}</td>
								<td>
									<div style="display:flex;align-items:center;gap:8px">
										<div class="prog" style="flex:1">
											<div
												class="prog__fill ok"
												style="width:{r.pct}%;background:{r.activity.id
													? r.activity.color
													: 'var(--mute)'}"
											></div>
										</div>
										<span style="font-size:12px;color:var(--slate);width:32px;text-align:right">
											{r.pct}%
										</span>
									</div>
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		{/if}
	{/if}
</div>

<AppDialog
	open={exportUser !== null || exportProject !== null}
	onOpenChange={(v) => {
		if (!v) closeExportModal();
	}}
	maxWidth="sm:max-w-md"
>
	{#snippet titleContent()}
		<Dialog.Title class="text-base font-bold text-[var(--ink)]">
			{#if exportUser}
				{i18n.t('reports.export.timesheetTitle', {
					name: `${exportUser.firstName} ${exportUser.lastName}`
				})}
			{:else if exportProject}
				{i18n.t('reports.export.kostenkontrolleTitle', { title: exportProject.title })}
			{/if}
		</Dialog.Title>
	{/snippet}
	<p style="font-size:13px;color:var(--slate);margin:0 0 16px">
		{#if exportUser}
			{i18n.t('reports.export.hintTimesheet')}
		{:else}
			{i18n.t('reports.export.hintKostenkontrolle')}
		{/if}
	</p>
	<DateRangeInput
		bind:from={exportFrom}
		bind:to={exportTo}
		fromId="export-from"
		toId="export-to"
		fromLabel={i18n.t('common.from')}
		toLabel={i18n.t('common.to')}
	/>
	{#if exportError}
		<p style="color:var(--danger);font-size:13px;margin-top:12px">{exportError}</p>
	{/if}
	{#snippet footer()}
		<Button variant="outline" onclick={closeExportModal}>{i18n.t('common.cancel')}</Button>
		<Button
			variant="default"
			onclick={downloadExport}
			disabled={exportBusy || !exportFrom || !exportTo}
		>
			{exportBusy ? i18n.t('reports.export.creating') : i18n.t('reports.export.downloadExcel')}
		</Button>
	{/snippet}
</AppDialog>
