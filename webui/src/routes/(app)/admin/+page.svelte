<script lang="ts">
	import { resolve } from '$app/paths';
	import { i18n } from '#lib/i18n/index.js';
	let { data } = $props();
</script>

<div class="page">
	<div class="page__header">
		<div>
			<h1 class="page__title">{i18n.t('admin.title')}</h1>
			<p class="page__sub">{i18n.t('admin.subtitle')}</p>
		</div>
	</div>

	<div class="grid-3 grid" style="margin-bottom:var(--s-8)">
		<a
			href={resolve('/(app)/admin/organizations')}
			class="kpi"
			style="text-decoration:none;cursor:pointer"
		>
			<div class="kpi__label">{i18n.t('admin.kpi.orgs')}</div>
			<div class="kpi__value">{data.orgs.length}</div>
			<div class="kpi__delta">→ {i18n.t('admin.manageAll')}</div>
		</a>
		<a href={resolve('/(app)/admin/users')} class="kpi" style="text-decoration:none;cursor:pointer">
			<div class="kpi__label">{i18n.t('admin.kpi.users')}</div>
			<div class="kpi__value">{data.totalUsers}</div>
			<div class="kpi__delta">→ {i18n.t('admin.manageAll')}</div>
		</a>
		<div class="kpi">
			<div class="kpi__label">{i18n.t('admin.kpi.entries')}</div>
			<div class="kpi__value">{data.totalEntries}</div>
		</div>
		<a
			href={resolve('/(app)/admin/agent-reports')}
			class="kpi"
			style="text-decoration:none;cursor:pointer"
			data-testid="admin-agent-reports-tile"
		>
			<div class="kpi__label">{i18n.t('admin.kpi.agentReports')}</div>
			<div class="kpi__value">{data.openReports}</div>
			<div class="kpi__delta">→ {i18n.t('nav.adminAgentReports')}</div>
		</a>
	</div>

	<div class="grid-2 grid">
		<div class="card">
			<div class="card__hd">{i18n.t('admin.orgs.title')}</div>
			{#each data.orgs as org (org.id)}
				<a
					href={resolve('/(app)/admin/organizations/[id]', { id: org.id })}
					style="display:flex;align-items:center;justify-content:space-between;padding:10px 0;border-bottom:1px solid var(--line);text-decoration:none;color:inherit"
				>
					<span style="font-weight:600">{org.name}</span>
					<span style="font-size:12px;color:var(--slate)">
						{org.memberCount}
						{i18n.t('admin.orgs.col.members')}
					</span>
				</a>
			{/each}
			<a
				href={resolve('/(app)/admin/organizations')}
				class="btn btn--ghost"
				style="margin-top:var(--s-4);width:100%"
			>
				{i18n.t('admin.manageAll')}
			</a>
		</div>
		<div class="card">
			<div class="card__hd">{i18n.t('admin.quickAccess')}</div>
			<div style="display:flex;flex-direction:column;gap:8px;padding-top:var(--s-2)">
				<a href={resolve('/(app)/admin/organizations')} class="btn btn--ghost">
					{i18n.t('admin.manageOrgs')}
				</a>
				<a href={resolve('/(app)/admin/users')} class="btn btn--ghost">
					{i18n.t('nav.adminUsers')}
				</a>
				<a href={resolve('/(app)/admin/holidays')} class="btn btn--ghost">
					{i18n.t('nav.adminHolidays')}
				</a>
				<a href={resolve('/(app)/admin/agent-reports')} class="btn btn--ghost">
					{i18n.t('nav.adminAgentReports')}
				</a>
			</div>
		</div>
	</div>
</div>
