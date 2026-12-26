<script lang="ts">
	import { untrack } from 'svelte';
	import { resolve } from '$app/paths';
	import { attendance, reloadToday } from '#lib/attendance.svelte.js';
	import { stopwatch } from '#lib/stopwatch.svelte.js';
	import { formatHMS, remainingTargetSec } from '#lib/utils.js';
	import { i18n } from '#lib/i18n/index.js';

	/**
	 * Today's balance in the navigation (specs/012 R7): worked, target, saldo
	 * and where the time comes from — entries or the Stempeluhr. No buttons:
	 * the one clock is in the header.
	 */
	let { active = false }: { active?: boolean } = $props();

	// A timer that started, stopped or moved its start changes the day.
	const timer = $derived(`${stopwatch.state} ${stopwatch.startedAt}`);
	let counted = untrack(() => timer);
	$effect(() => {
		if (timer === counted) return;
		counted = timer;
		void reloadToday();
	});

	const mode = $derived(attendance.mode);
	const running = $derived(attendance.running);
	const workedSec = $derived(attendance.workedSec());
	const targetSec = $derived(attendance.day ? remainingTargetSec(attendance.day) : 0);
	const progressPct = $derived(targetSec > 0 ? Math.min(100, (workedSec / targetSec) * 100) : 0);
	const overtime = $derived(targetSec > 0 && workedSec >= targetSec);

	function pad(n: number) {
		return String(n).padStart(2, '0');
	}
	function hm(sec: number) {
		return `${Math.floor(sec / 3600)}:${pad(Math.floor((sec % 3600) / 60))}`;
	}
	function saldo(sec: number) {
		return `${sec >= 0 ? '+' : '−'}${hm(Math.abs(sec))}`;
	}

	const sub = $derived.by(() => {
		void i18n.locale;
		const source =
			mode === 'entries' ? i18n.t('recording.mode.entries') : i18n.t('recording.mode.clock');
		if (targetSec <= 0) return source;
		return `${i18n.t('daySummary.of', { target: hm(targetSec) })} · ${saldo(workedSec - targetSec)}`;
	});
</script>

<a
	href={resolve('/(app)/attendance')}
	class={[
		'day-sum',
		{ 'day-sum--active': active, 'day-sum--overtime': overtime, 'day-sum--running': running }
	]}
	data-testid="day-summary"
	data-mode={mode}
	aria-current={active ? 'page' : undefined}
	title={mode === 'entries' ? i18n.t('daySummary.titleEntries') : i18n.t('daySummary.titleClock')}
>
	<span class="day-sum__track" aria-hidden="true">
		<span class="day-sum__fill" style="width: {progressPct}%"></span>
	</span>
	{#if running}<span class="day-sum__dot" aria-hidden="true"></span>{/if}
	<span class="day-sum__time">{formatHMS(workedSec)}</span>
	<span class="day-sum__sub">{sub}</span>
</a>

<style>
	.day-sum {
		position: relative;
		display: flex;
		align-items: center;
		gap: 8px;
		min-height: 34px;
		margin: 2px 0 4px;
		padding: 0 10px;
		border-radius: var(--r-2);
		background: rgba(0, 0, 0, 0.22);
		box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.06);
		color: rgba(255, 255, 255, 0.92);
		text-decoration: none;
		overflow: hidden;
	}

	.day-sum:hover {
		background: rgba(0, 0, 0, 0.3);
	}

	.day-sum--active {
		box-shadow:
			inset 0 0 0 1px rgba(255, 255, 255, 0.14),
			0 0 0 1px rgba(212, 175, 55, 0.35);
	}

	.day-sum__track {
		position: absolute;
		inset: 0;
		pointer-events: none;
	}

	.day-sum__fill {
		display: block;
		height: 100%;
		background: linear-gradient(90deg, rgba(34, 197, 94, 0.45), rgba(74, 222, 128, 0.3));
		transition: width 0.45s ease;
	}

	.day-sum--overtime .day-sum__fill {
		background: linear-gradient(90deg, rgba(245, 158, 11, 0.55), rgba(251, 191, 36, 0.35));
	}

	.day-sum__dot {
		position: relative;
		width: 6px;
		height: 6px;
		border-radius: 50%;
		background: #4ade80;
		flex-shrink: 0;
	}

	.day-sum__time {
		position: relative;
		font-family: var(--font-mono);
		font-size: 13px;
		font-weight: 700;
		font-variant-numeric: tabular-nums;
		flex-shrink: 0;
	}

	.day-sum__sub {
		position: relative;
		font-size: 10px;
		font-weight: 600;
		color: rgba(255, 255, 255, 0.6);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		min-width: 0;
	}
</style>
