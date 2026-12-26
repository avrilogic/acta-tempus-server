<script lang="ts">
	import { formatHoursShort } from '#lib/utils.js';
	import { i18n } from '#lib/i18n/index.js';

	let { data } = $props();
</script>

<div class="page">
	<div class="page__header">
		<div>
			<h1 class="page__title">
				{i18n.t('team.title')}
				{data.organization?.name ?? i18n.t('team.title')}
			</h1>
			<p class="page__sub">{i18n.t('team.subtitleCount', { n: data.users.length })}</p>
		</div>
	</div>

	<div class="grid-3 grid">
		{#each data.users as user (user.id)}
			<div class="card">
				<div class="row gap-3" style="margin-bottom:var(--s-4)">
					<div class="avatar-box lg" style="background:{user.color}">{user.initials}</div>
					<div>
						<div style="font-weight:700;font-size:16px">{user.firstName} {user.lastName}</div>
						<div style="color:var(--slate);font-size:12px;margin-top:2px">{user.jobTitle}</div>
					</div>
				</div>
				<div style="border-top:1px solid var(--line);padding-top:var(--s-3)">
					<div
						style="font-size:11px;font-weight:700;letter-spacing:0.12em;text-transform:uppercase;color:var(--slate);margin-bottom:4px"
					>
						{i18n.t('team.totalHours')}
					</div>
					<div style="font-family:var(--font-mono);font-size:22px;font-weight:700">
						{formatHoursShort(data.spentByUser[user.id] ?? 0)} h
					</div>
				</div>
			</div>
		{/each}
	</div>
</div>
