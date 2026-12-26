<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import * as Select from '#lib/components/ui/select/index.js';
	import * as Tabs from '#lib/components/ui/tabs/index.js';
	import AgentReportDetail from '#lib/components/agent/AgentReportDetail.svelte';
	import {
		REPORT_KINDS,
		REPORT_SOURCES,
		type ReportKind,
		type ReportSource
	} from '#lib/agent/report.js';
	import { errorText } from '#lib/api.js';
	import { listReports, type ReportStatus } from '#lib/calls/agents.js';
	import { browserQuery, refreshAll } from '#lib/refresh.svelte.js';
	import { i18n, i18nFormat } from '#lib/i18n/index.js';

	/** Reports from agents over MCP and from people in the user menu (specs/014 US2, US5, contracts/ui.md). */

	let status = $state<ReportStatus | 'all'>('open');
	let kind = $state<'all' | ReportKind>('all');
	let source = $state<'all' | ReportSource>('all');

	const asked = $derived(
		browserQuery(() =>
			listReports({
				status,
				kind: kind === 'all' ? undefined : kind,
				source: source === 'all' ? undefined : source
			})
		)
	);

	const openId = $derived(page.url.searchParams.get('report'));

	const kindItems = $derived([
		{ value: 'all', label: i18n.t('agentReports.kind.all') },
		...REPORT_KINDS.map((k) => ({ value: k, label: i18n.t(`agentReports.kind.${k}`) }))
	]);
	const sourceItems = $derived([
		{ value: 'all', label: i18n.t('agentReports.source.all') },
		...REPORT_SOURCES.map((k) => ({ value: k, label: i18n.t(`agentReports.source.${k}`) }))
	]);

	function open(id: string | null) {
		const url =
			resolve('/(app)/admin/agent-reports') + (id ? `?report=${encodeURIComponent(id)}` : '');
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved above, plus a query
		void goto(url, { replace: true, reset: false });
	}

	function when(ms: number) {
		const at = new Date(ms);
		return `${i18nFormat.formatDate(at, i18n.locale)} ${i18nFormat.formatTime(at, i18n.locale)}`;
	}
</script>

<div class="page">
	<div class="page__header">
		<div>
			<h1 class="page__title">{i18n.t('agentReports.title')}</h1>
			<p class="page__sub">{i18n.t('agentReports.subtitle')}</p>
		</div>
	</div>

	<svelte:boundary>
		{const { reports, counts, forwardConfigured } = $derived(await asked)}
		<p class="muted" data-testid="agent-reports-forward">
			{forwardConfigured ? i18n.t('agentReports.forwardOn') : i18n.t('agentReports.forwardOff')}
		</p>
		<div class="toolbar">
			<Tabs.Root bind:value={status}>
				<Tabs.List>
					{#each ['open', 'done', 'discarded'] as const as s (s)}
						<Tabs.Trigger value={s} data-testid="agent-reports-tab-{s}">
							{i18n.t(`agentReports.status.${s}`)} ({counts[s]})
						</Tabs.Trigger>
					{/each}
					<Tabs.Trigger value="all" data-testid="agent-reports-tab-all">
						{i18n.t('agentReports.status.all')}
					</Tabs.Trigger>
				</Tabs.List>
			</Tabs.Root>
			<div class="filters">
				<Select.Root type="single" bind:value={source} items={sourceItems}>
					<Select.Trigger
						class="w-[150px]"
						aria-label={i18n.t('agentReports.source.all')}
						data-testid="agent-reports-source"
					>
						{sourceItems.find((k) => k.value === source)?.label}
					</Select.Trigger>
					<Select.Content>
						{#each sourceItems as item (item.value)}
							<Select.Item value={item.value} label={item.label} />
						{/each}
					</Select.Content>
				</Select.Root>
				<Select.Root type="single" bind:value={kind} items={kindItems}>
					<Select.Trigger
						class="w-[150px]"
						aria-label={i18n.t('agentReports.kind.all')}
						data-testid="agent-reports-kind"
					>
						{kindItems.find((k) => k.value === kind)?.label}
					</Select.Trigger>
					<Select.Content>
						{#each kindItems as item (item.value)}
							<Select.Item value={item.value} label={item.label} />
						{/each}
					</Select.Content>
				</Select.Root>
			</div>
		</div>

		<section class="card">
			{#if reports.length === 0}
				<p class="empty" data-testid="agent-reports-empty">{i18n.t('agentReports.empty')}</p>
			{:else}
				<ul class="reports">
					{#each reports as r (r.id)}
						<li>
							<button
								type="button"
								class="row"
								data-testid="agent-report-row"
								data-number={r.number}
								onclick={() => open(r.id)}
							>
								<span class="row__number">#{r.number}</span>
								<span class="row__main">
									<span class="row__title">
										<Badge variant={r.kind === 'bug' ? 'destructive' : 'secondary'}>
											{i18n.t(`agentReports.kind.${r.kind}`)}
										</Badge>
										<span class="row__text">{r.title}</span>
										{#if r.count > 1}
											<span class="row__count">
												{i18n.t('agentReports.repeats', { count: r.count })}
											</span>
										{/if}
									</span>
									<span class="row__meta">
										<span data-testid="agent-report-row-source">
											{i18n.t(`agentReports.source.${r.source}`)}
										</span>
										{#if r.source === 'person'}
											{#if r.page}<span class="row__page">{r.page}</span>{/if}
										{:else}
											<span>{r.client}</span>
										{/if}
										<span>{[r.personName, r.orgName].filter(Boolean).join(' · ')}</span>
										{#if r.screenshot}
											<span>{i18n.t('agentReports.withScreenshot')}</span>
										{/if}
										<span>{when(r.lastAt)}</span>
										{#if status === 'all'}
											<span>{i18n.t(`agentReports.status.${r.status}`)}</span>
										{/if}
									</span>
								</span>
								<span class="row__forward" data-testid="agent-report-row-forward">
									{#if r.forward === 'failed'}
										<span class="forward--failed">{i18n.t('agentReports.forward.failed')}</span>
									{:else if r.forward === 'pending'}
										{i18n.t('agentReports.forward.pending')}
									{:else if r.postgateNumber !== null}
										postgate #{r.postgateNumber}
									{:else if r.giteaIssue}
										Gitea #{r.giteaIssue}
									{/if}
								</span>
							</button>
						</li>
					{/each}
				</ul>
			{/if}
		</section>

		{#snippet pending()}
			<p class="muted">…</p>
		{/snippet}
		{#snippet failed(error)}
			<p class="muted">{errorText(error)}</p>
		{/snippet}
	</svelte:boundary>
</div>

{#if openId}
	<AgentReportDetail id={openId} onClose={() => open(null)} onChanged={() => refreshAll()} />
{/if}

<style>
	.filters {
		display: flex;
		flex-wrap: wrap;
		gap: 8px;
	}
	.row__page {
		font-family: var(--font-mono, ui-monospace, monospace);
		overflow-wrap: anywhere;
	}
	.toolbar {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
		margin-bottom: var(--s-4);
	}
	.muted {
		color: var(--slate);
		font-size: 13px;
		margin: 0 0 var(--s-4);
	}
	.empty {
		color: var(--slate);
		margin: 0;
		padding: var(--s-4) 0;
	}
	.reports {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.reports li + li {
		border-top: 1px solid var(--line);
	}
	.row {
		display: grid;
		grid-template-columns: auto 1fr auto;
		align-items: start;
		gap: 12px;
		width: 100%;
		padding: 12px 4px;
		background: none;
		border: 0;
		text-align: left;
		cursor: pointer;
		color: inherit;
	}
	.row:hover {
		background: var(--bg-soft, #f7f8fa);
	}
	.row__number {
		min-width: 4ch;
		font-variant-numeric: tabular-nums;
		color: var(--slate);
		font-weight: 600;
	}
	.row__main {
		display: flex;
		flex-direction: column;
		gap: 4px;
		min-width: 0;
	}
	.row__title {
		display: flex;
		align-items: center;
		gap: 8px;
		min-width: 0;
	}
	.row__text {
		font-weight: 600;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.row__count {
		color: var(--slate);
		font-size: 13px;
	}
	.row__meta {
		display: flex;
		flex-wrap: wrap;
		gap: 4px 12px;
		color: var(--slate);
		font-size: 12.5px;
	}
	.row__forward {
		color: var(--slate);
		font-size: 12.5px;
		white-space: nowrap;
	}
	.forward--failed {
		color: var(--danger, #a8312e);
	}
	@media (max-width: 640px) {
		.row {
			grid-template-columns: auto 1fr;
		}
		.row__forward {
			grid-column: 2;
		}
		.row__title {
			flex-wrap: wrap;
		}
		.row__text {
			white-space: normal;
		}
	}
</style>
