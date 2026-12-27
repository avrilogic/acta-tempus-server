<script lang="ts">
	import { resolve } from '$app/paths';
	import AgentMarker from '#lib/components/agent/AgentMarker.svelte';
	import { getContext } from 'svelte';
	import { formatHM } from '#lib/utils.js';
	import type { TimeEntry } from '#lib/types.js';
	import { page } from '$app/state';
	import { Button } from '#lib/components/ui/button/index.js';
	import { i18n } from '#lib/i18n/index.js';
	import AttachmentsSection from '#lib/components/files/AttachmentsSection.svelte';
	import AttachmentButton from '#lib/components/files/AttachmentButton.svelte';

	let { data } = $props();

	const openEditModal = getContext<(entry: TimeEntry) => void>('openEditModal');
	const openNewEntryModal = getContext<(projectId?: string) => void>('openNewEntryModal');
	const openDocs = getContext<(entry: TimeEntry) => void>('openDocs');

	const project = $derived(data.projects.find((p) => p.id === page.params.id));
	const customer = $derived(data.customers.find((c) => c.id === project?.customerId));
	const lead = $derived(data.users.find((u) => u.id === project?.lead));

	const entries = $derived(data.bookings?.entries ?? []);
	const people = $derived(data.bookings?.people ?? []);
	const entryCount = $derived(people.reduce((n, p) => n + p.count, 0));
	const spentSec = $derived(data.bookings?.spentSec ?? 0);
	const spentH = $derived(spentSec / 3600);
	const budgetH = $derived(project?.budgetHours ?? 0);
	const pct = $derived(budgetH > 0 ? Math.min((spentH / budgetH) * 100, 100) : 0);
	const isOver = $derived(spentH > budgetH);
	const billableSec = $derived(people.reduce((s, p) => s + p.billableSec, 0));

	const getUser = (id: string) => data.users.find((u) => u.id === id);
	const contributors = $derived(
		people.flatMap((p) => {
			const user = getUser(p.userId);
			return user ? [{ user, sec: p.durationSec }] : [];
		})
	);
</script>

<div class="page">
	<div style="margin-bottom:var(--s-4)">
		<a href={resolve('/(app)/projects')} class="btn btn--text" style="display:inline-flex">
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
			{i18n.t('projects.detail.back')}
		</a>
	</div>

	{#if !project}
		<div class="card">{i18n.t('projects.detail.notFound')}</div>
	{:else}
		<div class="page__header">
			<div class="row gap-4">
				{#if customer}
					<div class="avatar-box lg" style="background:{customer.color}">{customer.initials}</div>
				{:else}
					<div class="avatar-box lg" style="background:#2B6CB0">AD</div>
				{/if}
				<div>
					<h1 class="page__title">
						{project.title}
						<AgentMarker via={project.agentVia} compact />
					</h1>
					<p class="page__sub">
						{[customer?.name, project.description].filter(Boolean).join(' · ') || '—'}
					</p>
				</div>
			</div>
			<div class="page__actions">
				<Button variant="default" onclick={() => openNewEntryModal(project.id)}>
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
					{i18n.t('projects.detail.bookTime')}
				</Button>
			</div>
		</div>

		<!-- KPI tiles -->
		<div class="grid-4 grid" style="margin-bottom:var(--s-6)">
			<div class="kpi">
				<div class="kpi__label">{i18n.t('projects.detail.booked')}</div>
				<div class="kpi__value">{i18n.formatNumber(spentH, 1)}<span class="unit">h</span></div>
				<div class="kpi__delta">
					{i18n.t('projects.detail.ofBudget', { h: i18n.formatNumber(budgetH) })}
				</div>
			</div>
			<div class="kpi">
				<div class="kpi__label">{i18n.t('projects.detail.budgetUsed')}</div>
				<div
					class="kpi__value"
					style="color:{isOver ? 'var(--danger)' : pct >= 80 ? 'var(--warning)' : 'var(--success)'}"
				>
					{Math.round(pct)}<span class="unit">%</span>
				</div>
				<div class="kpi__delta">
					<div class="prog" style="flex:1">
						<div
							class="prog__fill {isOver ? 'over' : pct >= 80 ? 'warn' : 'ok'}"
							style="width:{pct}%"
						></div>
					</div>
				</div>
			</div>
			<div class="kpi">
				<div class="kpi__label">{i18n.t('projects.detail.billable')}</div>
				<div class="kpi__value">
					{i18n.formatHoursShort(billableSec)}<span class="unit">h</span>
				</div>
				<div class="kpi__delta">
					{spentSec > 0 ? Math.round((billableSec / spentSec) * 100) : 0}{i18n.t(
						'projects.detail.ofEffort'
					)}
				</div>
			</div>
			<div class="kpi">
				<div class="kpi__label">{i18n.t('projects.detail.bookings')}</div>
				<div class="kpi__value">{entryCount}</div>
				<div class="kpi__delta">
					{i18n.t('projects.detail.members', { n: contributors.length })}
				</div>
			</div>
		</div>

		<!-- 2-column layout -->
		<div class="grid-aside grid gap-6">
			<!-- Left: bookings -->
			<div class="col gap-4">
				<div class="card">
					<div class="card__hd">
						<h3 class="card__title">{i18n.t('projects.detail.bookings')}</h3>
						<span class="eyebrow muted">
							{i18n.t('dashboard.section.entryCount', { n: entryCount })}
						</span>
					</div>
					{#if entries.length === 0}
						<p style="color:var(--slate);font-size:13px">{i18n.t('projects.detail.noBookings')}</p>
					{:else}
						<div
							class="entries"
							style="border:none;border-radius:0;margin:0 calc(-1 * var(--s-6)) calc(-1 * var(--s-6))"
						>
							{#each entries as entry (entry.id)}
								{const user = $derived(getUser(entry.userId))}
								<div class="entry">
									<div class="entry__time">
										{i18n.formatDate(entry.date)}<br />
										<span style="color:var(--mute)">{formatHM(entry.durationSec)}</span>
									</div>
									<div class="entry__info">
										<div class="h">{entry.description || '—'}</div>
										<div class="s">
											{#if user}
												<div
													class="avatar-box sm"
													style="background:{user.color};width:18px;height:18px;font-size:9px"
												>
													{user.initials}
												</div>
												<span>{user.firstName} {user.lastName}</span>
											{/if}
											{#if !entry.billable}<span class="badge badge--grey">
													{i18n.t('entry.badge.internal')}
												</span>{/if}
										</div>
									</div>
									<div class="entry__dur">{i18n.formatHoursShort(entry.durationSec)} h</div>
									<div class="entry__actions">
										<AttachmentButton
											count={entry.documentCount ?? 0}
											onclick={() => openDocs(entry)}
										/>
										<Button
											variant="outline"
											size="icon-sm"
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
										</Button>
									</div>
								</div>
							{/each}
						</div>
					{/if}
				</div>
			</div>

			<!-- Right: customer info + contributors -->
			<div class="col gap-4">
				{#if customer}
					<div class="card">
						<div class="card__hd">
							<h3 class="card__title">{i18n.t('projects.customer')}</h3>
						</div>
						<div class="row gap-3" style="margin-bottom:var(--s-4)">
							<div class="avatar-box lg" style="background:{customer.color}">
								{customer.initials}
							</div>
							<div>
								<div style="font-weight:700;font-size:16px">{customer.name}</div>
								<div style="color:var(--slate);font-size:13px">{customer.city}</div>
							</div>
						</div>
						<a
							href={resolve('/(app)/customers')}
							class="btn btn--ghost btn--sm"
							style="width:100%;justify-content:center"
						>
							{i18n.t('projects.detail.toCustomer')}
							<svg
								width="12"
								height="12"
								viewBox="0 0 24 24"
								fill="none"
								stroke="currentColor"
								stroke-width="2"
							>
								<polyline points="9 18 15 12 9 6" />
							</svg>
						</a>
					</div>
				{/if}

				{#if lead}
					<div class="card">
						<div class="card__hd">
							<h3 class="card__title">{i18n.t('projects.lead')}</h3>
						</div>
						<div class="row gap-3">
							<div class="avatar-box" style="background:{lead.color}">{lead.initials}</div>
							<div>
								<div style="font-weight:600">{lead.firstName} {lead.lastName}</div>
								<div style="color:var(--slate);font-size:12px">{lead.jobTitle}</div>
							</div>
						</div>
					</div>
				{/if}

				<div class="card">
					<div class="card__hd">
						<h3 class="card__title">{i18n.t('projects.detail.membersTitle')}</h3>
						<span class="eyebrow muted">{contributors.length}</span>
					</div>
					<div class="col gap-3">
						{#each contributors as { user, sec } (user.id)}
							<div class="row gap-3" style="justify-content:space-between">
								<div class="row gap-2">
									<div class="avatar-box" style="background:{user.color}">{user.initials}</div>
									<div>
										<div style="font-weight:600;font-size:13px">
											{user.firstName}
											{user.lastName}
										</div>
										<div style="color:var(--slate);font-size:11px">{user.jobTitle}</div>
									</div>
								</div>
								<span style="font-family:var(--font-mono);font-size:13px;color:var(--slate)">
									{i18n.formatHoursShort(sec)} h
								</span>
							</div>
						{/each}
					</div>
				</div>

				<div class="card">
					<div class="card__hd">
						<h3 class="card__title">{i18n.t('projects.description')}</h3>
					</div>
					<p style="font-size:14px;color:var(--slate);margin:0;line-height:1.6">
						{project.description}
					</p>
				</div>

				<!-- Project documents (docu/feat/collaboration D2) -->
				<div class="card" data-testid="project-documents">
					<div class="card__hd">
						<div>
							<h3 class="card__title">{i18n.t('files.projectDocuments')}</h3>
							<p class="card__sub">{i18n.t('files.projectDocumentsSub')}</p>
						</div>
					</div>
					<AttachmentsSection
						target={{ projectId: project.id }}
						emptyText={i18n.t('files.projectDocumentsEmpty')}
						compact
					/>
				</div>
			</div>
		</div>
	{/if}
</div>
