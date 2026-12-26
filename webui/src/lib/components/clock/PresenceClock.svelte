<script lang="ts">
	import { resolve } from '$app/paths';
	import * as Popover from '#lib/components/ui/popover/index.js';
	import ProjectCombobox from '#lib/components/ProjectCombobox.svelte';
	import { attendance } from '#lib/attendance.svelte.js';
	import { stopwatch, refreshTimer } from '#lib/stopwatch.svelte.js';
	import { switchTask } from '#lib/timer-actions.js';
	import { errorMessage } from '#lib/api.js';
	import {
		clockIn as startSession,
		clockOut as endSession,
		type SessionType
	} from '#lib/calls/attendance.js';
	import { refreshAll } from '#lib/refresh.svelte.js';
	import { formatHMS } from '#lib/utils.js';
	import { i18n } from '#lib/i18n/index.js';
	import { toast } from 'svelte-sonner';
	import type { Customer, Project } from '#lib/types.js';

	/**
	 * The Stempeluhr in the header, the one clock of the clock mode (specs/012
	 * R7, US5): time present today, clock in and out, a business trip. A task
	 * timer started from its menu runs as a second line inside it; its time
	 * does not count toward working time, and clocking out books it.
	 */
	let {
		projects,
		customers,
		organizationName,
		onStartTask,
		onEditTask,
		onStopTask
	}: {
		projects: Project[];
		customers: Customer[];
		organizationName: string;
		/** Opens the timer dialog to start a task. */
		onStartTask: () => void;
		/** Opens the timer dialog for the running task. */
		onEditTask: () => void;
		/** Stops the task, books it and opens the entry. */
		onStopTask: () => void;
	} = $props();

	let tick = $state(0);
	$effect(() => {
		const id = setInterval(() => (tick = tick + 1), 1000);
		return () => clearInterval(id);
	});

	const taskSec = $derived.by(() => {
		void tick;
		return Math.floor(stopwatch.elapsedMs() / 1000);
	});

	const task = $derived(
		stopwatch.state !== 'idle' && stopwatch.projectId
			? (projects.find((p) => p.id === stopwatch.projectId) ?? null)
			: null
	);

	function pad(n: number) {
		return String(n).padStart(2, '0');
	}
	function clock(ms: number) {
		const d = new Date(ms);
		return `${pad(d.getHours())}:${pad(d.getMinutes())}`;
	}

	const status = $derived.by(() => {
		void i18n.locale;
		const open = attendance.openRecord;
		if (open) {
			const trip = open.type === 'business_trip' ? ` · ${i18n.t('attendance.businessTrip')}` : '';
			return `${i18n.t('presence.since', { time: clock(open.clockedIn) })}${trip}`;
		}
		return attendance.status === 'done' ? i18n.t('presence.out') : i18n.t('presence.notIn');
	});

	let busy = $state(false);
	let menuOpen = $state(false);

	async function clockIn(type: SessionType) {
		busy = true;
		menuOpen = false;
		try {
			await startSession(type);
			await refreshAll();
		} catch (err) {
			toast.error(errorMessage(err, i18n.t('entryMenu.failed')));
		} finally {
			busy = false;
		}
	}

	async function clockOut() {
		const open = attendance.openRecord;
		if (!open) return;
		busy = true;
		try {
			if (await endSession(open.id)) {
				// The running task ended with the presence (specs/012 R9).
				await refreshTimer();
				toast.success(i18n.t('presence.taskBooked'));
			}
			await refreshAll();
		} catch (err) {
			toast.error(errorMessage(err, i18n.t('entryMenu.failed')));
		} finally {
			busy = false;
		}
	}

	function nameOf(id: string) {
		return projects.find((p) => p.id === id)?.title ?? '';
	}
</script>

<div
	class={['pc', { 'pc--in': attendance.status === 'working' }]}
	data-testid="presence-clock"
	data-status={attendance.status}
>
	<div class="pc__pulse"></div>
	<div class="pc__body">
		<a class="pc__time" href={resolve('/(app)/attendance')} title={i18n.t('presence.toAttendance')}>
			{formatHMS(attendance.presentSec())}
		</a>
		<div class="pc__meta">
			<span class="pc__status">{status}</span>
			{#if task}
				<span class="pc__task" data-testid="presence-task">
					<ProjectCombobox
						{projects}
						{customers}
						value={stopwatch.projectId}
						internalLabel={organizationName}
						align="end"
						onSelect={(id) => void switchTask(id, nameOf)}
					>
						{#snippet trigger({ props })}
							<button
								{...props}
								type="button"
								class="pc__task-name"
								aria-label={i18n.t('timer.switch.pick')}
							>
								{task.title}
							</button>
						{/snippet}
					</ProjectCombobox>
					<button type="button" class="pc__task-time" onclick={onEditTask}>
						{formatHMS(taskSec)}
					</button>
					{#if stopwatch.state === 'running'}
						<button
							type="button"
							class="pc__mini"
							title={i18n.t('stopwatch.pauseTitle')}
							aria-label={i18n.t('stopwatch.pauseTitle')}
							onclick={() => stopwatch.pause()}
						>
							❚❚
						</button>
					{:else}
						<button
							type="button"
							class="pc__mini"
							title={i18n.t('stopwatch.resumeTitle')}
							aria-label={i18n.t('stopwatch.resumeTitle')}
							onclick={() => stopwatch.resume()}
						>
							▶
						</button>
					{/if}
					<button
						type="button"
						class="pc__mini pc__mini--stop"
						data-testid="presence-task-stop"
						title={i18n.t('stopwatch.stopAndBook')}
						aria-label={i18n.t('stopwatch.stopAndBook')}
						onclick={onStopTask}
					>
						■
					</button>
				</span>
			{/if}
		</div>
	</div>
	<div class="pc__btns">
		{#if attendance.status === 'working'}
			<button
				type="button"
				class="pc__btn pc__btn--out"
				data-testid="presence-clock-out"
				disabled={busy}
				onclick={clockOut}
			>
				{i18n.t('attendance.clockOut')}
			</button>
		{:else}
			<button
				type="button"
				class="pc__btn pc__btn--in"
				data-testid="presence-clock-in"
				disabled={busy}
				onclick={() => clockIn('work')}
			>
				{i18n.t('attendance.clockIn')}
			</button>
		{/if}
		<Popover.Root bind:open={menuOpen}>
			<Popover.Trigger>
				{#snippet child({ props })}
					<button
						{...props}
						type="button"
						class="pc__more"
						data-testid="presence-menu"
						aria-label={i18n.t('presence.menu')}
					>
						⋯
					</button>
				{/snippet}
			</Popover.Trigger>
			<Popover.Content align="end" class="w-60 p-1">
				<div class="pc-menu" role="menu">
					{#if attendance.status !== 'working'}
						<button
							type="button"
							role="menuitem"
							disabled={busy}
							onclick={() => clockIn('business_trip')}
						>
							{i18n.t('attendance.businessTripStart')}
						</button>
					{/if}
					{#if stopwatch.state === 'idle'}
						<button
							type="button"
							role="menuitem"
							data-testid="presence-task-start"
							onclick={() => {
								menuOpen = false;
								onStartTask();
							}}
						>
							{i18n.t('presence.startTask')}
						</button>
					{/if}
					<a role="menuitem" href={resolve('/(app)/attendance')} onclick={() => (menuOpen = false)}>
						{i18n.t('presence.toAttendance')}
					</a>
				</div>
			</Popover.Content>
		</Popover.Root>
	</div>
</div>

<style>
	.pc {
		display: flex;
		align-items: stretch;
		background: var(--paper);
		border: 1px solid var(--line);
		border-radius: var(--r-3);
		min-height: 40px;
		min-width: 360px;
		position: relative;
	}

	.pc--in {
		border-color: #16a34a;
		background: #f0fdf4;
	}

	.pc__pulse {
		width: 4px;
		background: var(--mute);
		flex-shrink: 0;
		border-radius: var(--r-3) 0 0 var(--r-3);
	}

	.pc--in .pc__pulse {
		background: #16a34a;
	}

	.pc__body {
		display: flex;
		align-items: center;
		gap: var(--s-3);
		padding: 0 var(--s-3);
		flex: 1;
		min-width: 0;
	}

	.pc__time {
		font-family: var(--font-mono);
		font-size: 18px;
		font-weight: 500;
		color: var(--ink);
		font-variant-numeric: tabular-nums;
		text-decoration: none;
		min-width: 84px;
	}

	.pc__meta {
		display: flex;
		flex-direction: column;
		min-width: 0;
		flex: 1;
		font-size: 12px;
		line-height: 1.25;
	}

	.pc__status {
		color: var(--slate);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	.pc__task {
		display: flex;
		align-items: center;
		gap: 6px;
		min-width: 0;
	}

	.pc__task-name {
		border: none;
		background: none;
		padding: 0;
		font: inherit;
		font-weight: 700;
		color: var(--ink);
		cursor: pointer;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		max-width: 160px;
	}

	.pc__task-time {
		border: none;
		background: none;
		padding: 0;
		font-family: var(--font-mono);
		font-size: 11px;
		color: var(--slate);
		cursor: pointer;
	}

	.pc__mini {
		border: none;
		background: none;
		font-size: 9px;
		color: var(--slate);
		cursor: pointer;
		padding: 0 2px;
	}

	.pc__mini--stop {
		color: var(--danger);
	}

	.pc__btns {
		display: flex;
		align-items: center;
		gap: 2px;
		padding-right: 4px;
	}

	.pc__btn {
		height: 30px;
		padding: 0 12px;
		border-radius: var(--r-2);
		border: 1px solid transparent;
		font-size: 12px;
		font-weight: 700;
		cursor: pointer;
	}

	.pc__btn--in {
		background: #16a34a;
		color: #fff;
	}

	.pc__btn--out {
		background: var(--white, #fff);
		border-color: var(--danger);
		color: var(--danger);
	}

	.pc__btn:disabled {
		opacity: 0.6;
		cursor: not-allowed;
	}

	.pc__more {
		width: 30px;
		height: 30px;
		border: none;
		background: transparent;
		border-radius: var(--r-2);
		color: var(--slate);
		font-size: 16px;
		cursor: pointer;
	}

	.pc__more:hover {
		background: rgba(0, 0, 0, 0.06);
	}

	.pc-menu {
		display: flex;
		flex-direction: column;
	}

	/* Phones: its own row below the title, like the task timer (layout.css). */
	@media (max-width: 900px) {
		.pc {
			order: 10;
			flex: 1 1 100%;
			min-width: 0;
			max-width: 100%;
		}
	}

	.pc-menu button,
	.pc-menu a {
		text-align: left;
		padding: 7px 10px;
		border: none;
		background: none;
		border-radius: var(--r-2);
		font-size: 13px;
		color: var(--ink);
		text-decoration: none;
		cursor: pointer;
	}

	.pc-menu button:hover,
	.pc-menu a:hover {
		background: var(--paper-2);
	}
</style>
