<!-- Choice of a time of day (specs/011 D7): first the hour, then the minute in
	steps of `minuteStep`, plus "Jetzt". Two choices set the time. Arrow keys
	move inside each grid; no wheel, no dial (research R2). -->
<script lang="ts">
	import { tick, untrack } from 'svelte';
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { ArrowLeft01Icon } from '@hugeicons/core-free-icons';
	import { i18n } from '#lib/i18n/index.js';
	import { cn } from '#lib/utils.js';
	import { isTimeValue, timeOf } from '#lib/datetime-input/format.js';

	let {
		value = '',
		minuteStep = 5,
		touch = false,
		onpick
	}: {
		value?: string;
		minuteStep?: number;
		touch?: boolean;
		onpick: (value: string) => void;
	} = $props();

	const pad = (n: number) => String(n).padStart(2, '0');
	const current = $derived(
		isTimeValue(value) ? value.split(':').map(Number) : ([null, null] as const)
	);

	let mode = $state<'hour' | 'minute'>('hour');
	let hour = $state<number>(untrack(() => current[0] ?? new Date().getHours()));
	let grid = $state<HTMLElement | null>(null);

	const hours = Array.from({ length: 24 }, (_, i) => i);
	const minutes = $derived(
		Array.from({ length: Math.ceil(60 / minuteStep) }, (_, i) => i * minuteStep)
	);

	async function chooseHour(h: number) {
		hour = h;
		mode = 'minute';
		await tick();
		focusMarked();
	}

	async function backToHours() {
		mode = 'hour';
		await tick();
		focusMarked();
	}

	function focusMarked() {
		(
			grid?.querySelector<HTMLElement>('[data-picker-focus]') ??
			grid?.querySelector<HTMLElement>('button')
		)?.focus();
	}

	/** Roving focus: arrows move by one button or one row. */
	function onGridKey(e: KeyboardEvent, columns: number) {
		const moves: Record<string, number> = {
			ArrowLeft: -1,
			ArrowRight: 1,
			ArrowUp: -columns,
			ArrowDown: columns
		};
		if (!(e.key in moves) || !grid) return;
		const buttons = [...grid.querySelectorAll<HTMLButtonElement>('button')];
		const index = buttons.indexOf(document.activeElement as HTMLButtonElement);
		if (index < 0) return;
		e.preventDefault();
		const next = Math.min(buttons.length - 1, Math.max(0, index + moves[e.key]));
		buttons[next].focus();
	}

	/** The minute button nearest to the current minute gets the focus. */
	const focusMinute = $derived.by(() => {
		const m = current[0] === hour && current[1] !== null ? current[1] : 0;
		return Math.min(Math.round(m / minuteStep) * minuteStep, minutes[minutes.length - 1]);
	});
</script>

<div class={cn('dt-time', touch && 'dt-time--touch')} data-testid="time-picker">
	<div class="dt-time__head">
		{#if mode === 'minute'}
			<button
				type="button"
				class="dt-time__back"
				onclick={backToHours}
				aria-label={i18n.t('dateInput.changeHour')}
				title={i18n.t('dateInput.changeHour')}
			>
				<HugeiconsIcon icon={ArrowLeft01Icon} strokeWidth={2} class="size-4" />
				<span class="dt-time__preview">{pad(hour)}:––</span>
			</button>
		{:else}
			<span class="dt-time__label">{i18n.t('dateInput.hours')}</span>
		{/if}
		<button type="button" class="dt-time__now" onclick={() => onpick(timeOf(new Date()))}>
			{i18n.t('dateInput.now')}
		</button>
	</div>

	{#if mode === 'hour'}
		<div
			bind:this={grid}
			class="dt-time__grid dt-time__grid--hours"
			role="group"
			aria-label={i18n.t('dateInput.hours')}
		>
			{#each hours as h (h)}
				<button
					type="button"
					class="dt-time__cell"
					aria-pressed={current[0] === h}
					tabindex={h === hour ? 0 : -1}
					data-picker-focus={h === hour ? '' : undefined}
					data-testid="time-hour-{h}"
					onkeydown={(e) => onGridKey(e, 6)}
					onclick={() => chooseHour(h)}
				>
					{pad(h)}
				</button>
			{/each}
		</div>
	{:else}
		<div
			bind:this={grid}
			class="dt-time__grid dt-time__grid--minutes"
			role="group"
			aria-label={i18n.t('dateInput.minutes')}
		>
			{#each minutes as m (m)}
				<button
					type="button"
					class="dt-time__cell"
					aria-pressed={current[0] === hour && current[1] === m}
					aria-label="{pad(hour)}:{pad(m)}"
					tabindex={m === focusMinute ? 0 : -1}
					data-picker-focus={m === focusMinute ? '' : undefined}
					data-testid="time-minute-{m}"
					onkeydown={(e) => onGridKey(e, 4)}
					onclick={() => onpick(`${pad(hour)}:${pad(m)}`)}
				>
					:{pad(m)}
				</button>
			{/each}
		</div>
	{/if}
</div>

<style>
	.dt-time {
		width: 17.5rem;
		padding: 10px;
		--dt-cell: 2.25rem;
	}
	.dt-time--touch {
		width: min(22rem, calc(100vw - 2rem));
		--dt-cell: 3rem;
	}
	.dt-time__head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		margin-bottom: 8px;
		min-height: 32px;
	}
	.dt-time__label {
		font-size: 11px;
		font-weight: 700;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: var(--slate);
	}
	.dt-time__back {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		height: 32px;
		padding: 0 8px 0 4px;
		border-radius: var(--r-3);
		color: var(--slate);
	}
	.dt-time__back:hover {
		background: var(--paper);
		color: var(--ink);
	}
	.dt-time__preview {
		font-family: var(--font-mono);
		font-weight: 600;
		color: var(--ink);
	}
	.dt-time__now {
		height: 30px;
		padding: 0 12px;
		border: 1px solid var(--line);
		border-radius: var(--r-3);
		background: var(--white);
		font-size: 12px;
		font-weight: 600;
	}
	.dt-time--touch .dt-time__now {
		height: 44px;
		padding: 0 16px;
		font-size: 14px;
	}
	.dt-time__now:hover {
		border-color: var(--line-strong);
	}
	.dt-time__grid {
		display: grid;
		gap: 4px;
		outline: none;
	}
	.dt-time__grid--hours {
		grid-template-columns: repeat(6, 1fr);
	}
	.dt-time__grid--minutes {
		grid-template-columns: repeat(4, 1fr);
	}
	.dt-time__cell {
		height: var(--dt-cell);
		border-radius: var(--r-3);
		font-family: var(--font-mono);
		font-size: 13px;
		color: var(--ink);
		font-variant-numeric: tabular-nums;
	}
	.dt-time--touch .dt-time__cell {
		font-size: 16px;
	}
	.dt-time__cell:hover {
		background: var(--paper);
	}
	.dt-time__cell[aria-pressed='true'] {
		background: var(--wine);
		color: var(--white);
	}
	.dt-time__cell:focus-visible,
	.dt-time__back:focus-visible,
	.dt-time__now:focus-visible {
		outline: 2px solid var(--wine);
		outline-offset: -2px;
	}
</style>
