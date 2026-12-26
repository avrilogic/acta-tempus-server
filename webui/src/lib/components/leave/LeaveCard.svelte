<script lang="ts">
	import { resolve } from '$app/paths';
	import { leaveBalance, listLeaves, pendingLeaves } from '#lib/calls/leave.js';
	import { browserQuery } from '#lib/refresh.svelte.js';
	import { can } from '#lib/store/user.js';
	import { i18n } from '#lib/i18n/index.js';
	import { addDays } from '#lib/leave/dates.js';
	import { formatDayMonth, formatDays } from '#lib/leave/format.js';
	import { recordLeave } from '#lib/leave-actions.js';
	import { localDateKey } from '#lib/utils.js';

	/**
	 * The dashboard's leave card (specs/010 UX, T025): days available this
	 * year, the next leave, and for admins the requests waiting for them.
	 */
	const today = localDateKey(new Date());
	const year = Number(today.slice(0, 4));

	// Of its own, so that only another right loads again, not every new user object.
	const approves = $derived($can('leave:approve'));

	const query = $derived(
		browserQuery(() =>
			Promise.all([
				leaveBalance(year),
				listLeaves(today, addDays(today, 365)),
				approves ? pendingLeaves() : []
			]).catch(() => null)
		)
	);

	const dm = (key: string) => formatDayMonth(key, i18n.locale);
</script>

<div class="card leave-card" data-testid="leave-card">
	<div class="card__hd">
		<h3 class="card__title">{i18n.t('leave.card.title')}</h3>
		<button type="button" class="leave-card__plan" onclick={() => recordLeave(today)}>
			{i18n.t('leave.card.plan')}
		</button>
	</div>
	<svelte:boundary>
		{const loaded = $derived(await query)}
		{#if loaded}
			{const [balance, [next], requests] = $derived(loaded)}
			{#if balance.hasAccount}
				<p class="leave-card__available" data-testid="leave-card-available">
					{i18n.t('leave.card.available', { days: formatDays(balance.available, i18n.locale) })}
				</p>
			{/if}
			<p class="muted">
				{#if next}
					{i18n.t('leave.card.next', {
						dates: next.from === next.to ? dm(next.from) : `${dm(next.from)}–${dm(next.to)}`
					})}
					{#if next.status === 'requested'}· {i18n.t('leave.requested.short')}{/if}
				{:else}
					{i18n.t('leave.card.none')}
				{/if}
			</p>
			{#if requests.length > 0}
				<a
					class="leave-card__requests"
					href="{resolve('/(app)/calendar')}?view=team&date={requests[0].from}"
					data-testid="leave-card-requests"
				>
					{requests.length === 1
						? i18n.t('leave.card.request')
						: i18n.t('leave.card.requests', { count: requests.length })}
				</a>
			{/if}
		{:else}
			<p class="muted">—</p>
		{/if}
		{#snippet pending()}
			<p class="muted">{i18n.t('common.loading')}</p>
		{/snippet}
	</svelte:boundary>
</div>

<style>
	.leave-card p {
		margin: 0 0 4px;
	}

	.leave-card__available {
		font-size: 18px;
		font-weight: 800;
		color: var(--ink);
	}

	.muted {
		font-size: 13px;
		color: var(--slate);
	}

	.leave-card__plan {
		border: none;
		background: none;
		color: var(--wine);
		font-size: 12px;
		font-weight: 700;
		cursor: pointer;
	}

	.leave-card__requests {
		display: inline-block;
		margin-top: 6px;
		padding: 4px 10px;
		border-radius: 999px;
		background: var(--wine-tint);
		color: var(--wine);
		font-size: 12px;
		font-weight: 700;
		text-decoration: none;
	}
</style>
