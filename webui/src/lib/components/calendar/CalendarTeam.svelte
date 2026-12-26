<script lang="ts">
	import { errorText } from '#lib/api.js';
	import { pendingLeaves, teamLeave } from '#lib/calls/leave.js';
	import { browserQuery } from '#lib/refresh.svelte.js';
	import { i18n } from '#lib/i18n/index.js';
	import { daysInMonth, isoWeekday, keyOf } from '#lib/leave/dates.js';
	import { formatDayMonth } from '#lib/leave/format.js';
	import { leaveDaysLabel } from '#lib/leave-actions.js';
	import { localDateKey } from '#lib/utils.js';
	import LeaveDecisionDialog from '#lib/components/leave/LeaveDecisionDialog.svelte';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import type { LeaveRow, TeamDayKind } from '#lib/leave/requests.js';

	/**
	 * The team's month (specs/010 US5, FR-017): members down, days across;
	 * leave, requests (hatched), absences — "abwesend" for members, the reason
	 * for admins — closures; holidays and the number away per day above.
	 * Approvers decide requests from the list above or from a requested day.
	 */
	let { year, month }: { year: number; month: number } = $props();

	const today = localDateKey(new Date());
	const from = $derived(keyOf(year, month, 1));
	const to = $derived(keyOf(year, month, daysInMonth(year, month)));

	const query = $derived(
		browserQuery(() =>
			Promise.all([teamLeave(from, to), pendingLeaves()]).then(
				([team, requests]) => ({ team, requests }),
				(err) => ({ failure: errorText(err) })
			)
		)
	);

	let onlyRequests = $state(false);
	type Decision = {
		id: string;
		version: number;
		name: string;
		from: string;
		to: string;
		days?: number;
		note?: string;
	};
	let deciding = $state<Decision | null>(null);

	const keys = $derived(
		Array.from({ length: daysInMonth(year, month) }, (_, i) => keyOf(year, month, i + 1))
	);

	const letters = $derived.by(() => {
		const names = i18n.weekdayShortNames();
		return (key: string) => names[isoWeekday(key) % 7].replace('.', '').slice(0, 2);
	});

	function kindLabel(kind: TeamDayKind) {
		void i18n.locale;
		switch (kind) {
			case 'leave':
				return i18n.t('attendance.absence.vacation');
			case 'requested':
				return i18n.t('leave.requested.label');
			case 'sick':
				return i18n.t('attendance.absence.sick');
			case 'other':
				return i18n.t('attendance.absence.other');
			case 'closure':
				return i18n.t('attendance.absence.closure');
			case 'away':
				return i18n.t('leave.team.away.label');
		}
	}

	function decisionFor(leave: LeaveRow | undefined, name: string): Decision | null {
		if (!leave || leave.status !== 'requested') return null;
		return {
			id: leave.id,
			version: leave.version,
			name,
			from: leave.from,
			to: leave.to,
			note: leave.note
		};
	}

	const dm = (key: string) => formatDayMonth(key, i18n.locale);
</script>

<svelte:boundary>
	{const loaded = $derived(await query)}
	{#if 'failure' in loaded}
		<div class="card" style="padding:24px;color:var(--danger);font-size:13px">
			{i18n.t('attendance.error.load', { message: loaded.failure })}
		</div>
	{:else}
		{const { team, requests } = $derived(loaded)}
		{#if team.approver}
			<div class="card requests" data-testid="team-requests">
				<div class="card__hd">
					<h3 class="card__title">{i18n.t('leave.team.openRequests')}</h3>
					<label class="filter">
						<Checkbox bind:checked={onlyRequests} data-testid="team-only-requests" />
						{i18n.t('leave.team.onlyRequests')}
					</label>
				</div>
				{#if requests.length === 0}
					<p class="muted">{i18n.t('leave.team.noRequests')}</p>
				{:else}
					<ul>
						{#each requests as r (r.id)}
							<li data-testid="team-request">
								<span class="requests__name">{r.name}</span>
								<span>{r.from === r.to ? dm(r.from) : `${dm(r.from)} – ${dm(r.to)}`}</span>
								<span class="muted">{leaveDaysLabel(r.days)}</span>
								<button
									type="button"
									class="requests__open"
									data-testid="team-request-open"
									onclick={() => (deciding = { ...r })}
								>
									{i18n.t('leave.decide.approve')} / {i18n.t('leave.decide.decline')}
								</button>
							</li>
						{/each}
					</ul>
				{/if}
			</div>
		{/if}

		<div class="card team-wrap">
			<table class="team" data-testid="calendar-team">
				<thead>
					<tr>
						<th class="team__name">{i18n.t('leave.team.member')}</th>
						{#each team.header as h (h.key)}
							<th
								class={[
									'team__day',
									{
										'team__day--weekend': isoWeekday(h.key) >= 6,
										'team__day--holiday': h.holiday !== null,
										'team__day--closure': h.closure !== null,
										'team__day--today': h.key === today
									}
								]}
								title={h.holiday || h.closure || undefined}
							>
								<span class="team__wd">{letters(h.key)}</span>
								<span>{Number(h.key.slice(8))}</span>
							</th>
						{/each}
					</tr>
					<tr class="team__count">
						<th></th>
						{#each team.header as h (h.key)}
							<th
								title={i18n.t('leave.team.away', { count: h.away })}
								data-testid="team-away"
								data-date={h.key}
							>
								{h.away > 0 ? h.away : ''}
							</th>
						{/each}
					</tr>
				</thead>
				<tbody>
					{#each team.members.filter((m) => !onlyRequests || Object.values(m.days).some((d) => d.kind === 'requested')) as m (m.id)}
						<tr data-testid="team-member" data-user={m.id}>
							<th class="team__name">
								<span class="team__dot" style="background:{m.color}"></span>{m.name}
							</th>
							{#each keys as key (key)}
								{const cell = $derived(m.days[key])}
								{const leave = $derived(
									cell?.leaveId ? team.leaves.find((l) => l.id === cell.leaveId) : undefined
								)}
								{const decision = $derived(team.approver ? decisionFor(leave, m.name) : null)}
								<td
									class={['team__cell', { 'team__cell--weekend': isoWeekday(key) >= 6 }]}
									data-date={key}
									data-kind={cell?.kind}
								>
									{#if cell}
										{#if decision}
											<button
												type="button"
												class={[
													`team__bar team__bar--${cell.kind}`,
													{ 'team__bar--half': cell.half }
												]}
												title={kindLabel(cell.kind)}
												data-testid="team-request-bar"
												onclick={() => (deciding = decision)}
											></button>
										{:else}
											<span
												class={[
													`team__bar team__bar--${cell.kind}`,
													{ 'team__bar--half': cell.half }
												]}
												title={kindLabel(cell.kind)}
											></span>
										{/if}
									{/if}
								</td>
							{/each}
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
		<div class="legend">
			{#each ['leave', 'requested', 'away', 'closure'] as const as k (k)}
				<span class="legend__item">
					<span class="team__bar team__bar--{k}"></span>{kindLabel(k)}
				</span>
			{/each}
		</div>
	{/if}
	{#snippet pending()}
		<div class="card" style="padding:32px;text-align:center;color:var(--mute);font-size:13px">
			{i18n.t('calendar.loading')}
		</div>
	{/snippet}
</svelte:boundary>

{#if deciding}
	<LeaveDecisionDialog request={deciding} onClose={() => (deciding = null)} />
{/if}

<style>
	.requests {
		margin-bottom: 16px;
	}

	.requests ul {
		list-style: none;
		margin: 8px 0 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 6px;
	}

	.requests li {
		display: grid;
		grid-template-columns: 180px 160px 1fr auto;
		align-items: center;
		gap: 10px;
		font-size: 13px;
	}

	.requests__name {
		font-weight: 700;
		color: var(--ink);
	}

	.requests__open {
		border: 1px solid var(--line);
		background: var(--white);
		border-radius: var(--r-2);
		padding: 4px 10px;
		font-size: 12px;
		font-weight: 600;
		cursor: pointer;
	}

	.requests__open:hover {
		border-color: var(--wine);
		color: var(--wine);
	}

	.filter {
		display: flex;
		align-items: center;
		gap: 6px;
		font-size: 12px;
		color: var(--slate);
	}

	.muted {
		margin: 0;
		font-size: 12px;
		color: var(--slate);
	}

	.team-wrap {
		padding: 8px;
		overflow-x: auto;
	}

	.team {
		border-collapse: separate;
		border-spacing: 0;
		font-size: 11px;
		min-width: 100%;
	}

	.team th,
	.team td {
		padding: 0;
	}

	.team__name {
		position: sticky;
		left: 0;
		z-index: 1;
		background: var(--white);
		text-align: left;
		padding: 4px 10px 4px 4px !important;
		min-width: 150px;
		font-size: 12px;
		font-weight: 600;
		color: var(--ink);
		white-space: nowrap;
	}

	.team__dot {
		display: inline-block;
		width: 8px;
		height: 8px;
		border-radius: 50%;
		margin-right: 6px;
	}

	.team__day {
		min-width: 26px;
		text-align: center;
		font-weight: 600;
		color: var(--slate);
		padding: 4px 0 !important;
	}

	.team__wd {
		display: block;
		font-size: 9px;
		color: var(--mute);
		font-weight: 700;
	}

	.team__day--weekend,
	.team__cell--weekend {
		background: var(--paper);
	}

	.team__day--holiday {
		background: var(--wine-tint);
		color: var(--wine);
	}

	.team__day--closure {
		background: #e4f3e8;
		color: #2e7d4f;
	}

	.team__day--today {
		box-shadow: inset 0 -2px 0 var(--wine);
	}

	.team__count th {
		font-size: 10px;
		font-weight: 700;
		color: var(--wine);
		text-align: center;
		height: 16px;
	}

	.team__cell {
		height: 26px;
		border-top: 1px solid var(--line);
		text-align: center;
	}

	.team__bar {
		display: block;
		width: 100%;
		height: 16px;
		border: none;
		padding: 0;
		margin: 0;
	}

	button.team__bar {
		cursor: pointer;
	}

	.team__bar--half {
		width: 50%;
	}

	.team__bar--leave {
		background: #7fa2bf;
	}

	.team__bar--requested {
		background: repeating-linear-gradient(135deg, #7fa2bf 0 3px, var(--white) 3px 6px);
		outline: 1px dashed var(--teal-soft);
		outline-offset: -1px;
	}

	.team__bar--sick {
		background: #f3d28f;
	}

	.team__bar--other,
	.team__bar--away {
		background: #dfe3e8;
		outline: 1px solid #c9cfd6;
		outline-offset: -1px;
	}

	.team__bar--closure {
		background: #a9d8b8;
	}

	.legend {
		display: flex;
		flex-wrap: wrap;
		gap: 14px;
		margin-top: 10px;
		font-size: 11px;
		color: var(--slate);
	}

	.legend__item {
		display: inline-flex;
		align-items: center;
		gap: 6px;
	}

	.legend__item .team__bar {
		width: 18px;
		height: 10px;
		display: inline-block;
	}
</style>
