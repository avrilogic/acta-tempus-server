<script lang="ts">
	import ProjectCombobox from '#lib/components/ProjectCombobox.svelte';
	import { stopwatch } from '#lib/stopwatch.svelte.js';
	import { startFromLastEnd, switchTask } from '#lib/timer-actions.js';
	import { lastBookingEnd, toTimeInput } from '#lib/datetime.js';
	import { formatHMS } from '#lib/utils.js';
	import { i18n } from '#lib/i18n/index.js';
	import type { Customer, Project } from '#lib/types.js';

	/**
	 * The task timer of the header (specs/008, specs/012): start, pause, edit,
	 * stop and book. While it runs, picking another project switches to it
	 * without a gap; when idle, "ab HH:MM" starts where today's last entry
	 * ended.
	 */
	let {
		projects,
		customers,
		organizationName,
		entries,
		userId,
		notBefore = null,
		onEdit,
		onSwitchDetails,
		onStop
	}: {
		projects: Project[];
		customers: Customer[];
		organizationName: string;
		entries: { userId: string; startedAt: number; durationSec: number }[];
		userId: string | undefined;
		/** Stempeluhr: today's latest clock-in, the earliest "ab" offer (specs/012). */
		notBefore?: number | null;
		/** Opens the timer dialog: start with a start time, or edit the running timer. */
		onEdit: () => void;
		/** Opens the timer dialog to switch with activity and description. */
		onSwitchDetails: (projectId: string | null) => void;
		/** Stops, books and opens the entry. */
		onStop: () => void;
	} = $props();

	const project = $derived(
		stopwatch.projectId ? (projects.find((p) => p.id === stopwatch.projectId) ?? null) : null
	);
	const customer = $derived(
		project?.customerId
			? (customers.find((c) => c.id === project.customerId) ?? null)
			: project
				? { name: organizationName }
				: null
	);

	let tick = $state(0);
	$effect(() => {
		// Every second while running; twice a minute when idle, for the "ab" offer.
		const ms = stopwatch.state === 'running' ? 1000 : 30_000;
		const id = setInterval(() => (tick = tick + 1), ms);
		return () => clearInterval(id);
	});

	const elapsedSec = $derived.by(() => {
		void tick;
		return Math.floor(stopwatch.elapsedMs() / 1000);
	});

	/** End of today's last entry, when nothing runs (FR-005). */
	const lastEnd = $derived.by(() => {
		void tick;
		if (stopwatch.state !== 'idle') return null;
		return lastBookingEnd(entries, userId, stopwatch.serverNow(), notBefore);
	});

	function nameOf(id: string) {
		return projects.find((p) => p.id === id)?.title ?? '';
	}

	function pick(projectId: string) {
		if (stopwatch.state === 'idle') stopwatch.setMeta({ projectId });
		else void switchTask(projectId, nameOf);
	}
</script>

<div class="sw {stopwatch.state}" style="position:relative">
	<div class="sw__pulse"></div>
	<div class="sw__body">
		<button
			type="button"
			class="sw__time"
			data-testid="stopwatch-time"
			title={stopwatch.state === 'idle' ? i18n.t('timer.startWithTime') : i18n.t('timer.edit')}
			onclick={onEdit}
		>
			{formatHMS(elapsedSec)}
		</button>
		<ProjectCombobox
			{projects}
			{customers}
			value={stopwatch.projectId}
			internalLabel={organizationName}
			align="end"
			onSelect={pick}
		>
			{#snippet trigger({ props })}
				<button
					{...props}
					type="button"
					class="sw__meta"
					data-testid="stopwatch-project"
					aria-label={stopwatch.state === 'idle'
						? i18n.t('stopwatch.pickProject')
						: i18n.t('timer.switch.pick')}
				>
					{#if project}
						<span class="proj">{project.title}</span>
						<span class="cust">{customer?.name}</span>
					{:else}
						<span class="placeholder">{i18n.t('stopwatch.pickProject')}</span>
						{#if stopwatch.state === 'idle'}
							<span style="font-size:10px;color:var(--mute);display:block;margin-top:1px">
								{i18n.t('stopwatch.pickToStart')}
							</span>
						{/if}
					{/if}
				</button>
			{/snippet}
			{#snippet footer({ close })}
				{#if stopwatch.state !== 'idle'}
					<button
						type="button"
						class="sw-switch-details"
						data-testid="timer-switch-details"
						onclick={() => {
							close();
							onSwitchDetails(null);
						}}
					>
						{i18n.t('timer.switch.withDetails')}
					</button>
				{/if}
			{/snippet}
		</ProjectCombobox>
	</div>
	<div class="sw__btns">
		{#if stopwatch.state === 'idle'}
			{#if project && lastEnd !== null}
				<button
					type="button"
					class="sw__from"
					data-testid="timer-play-last-end"
					title={i18n.t('timer.startFromTitle')}
					onclick={() => project && startFromLastEnd(project.id, lastEnd!)}
				>
					{i18n.t('timer.startFrom', { time: toTimeInput(lastEnd) })}
				</button>
			{/if}
			<button
				class="sw__btn primary"
				data-testid="timer-play"
				disabled={!project}
				onclick={() => project && stopwatch.start(project.id)}
				title={project ? i18n.t('stopwatch.startTitle') : i18n.t('stopwatch.needProject')}
				aria-label={i18n.t('stopwatch.startTitle')}
				style={!project ? 'opacity:0.35;cursor:not-allowed' : ''}
			>
				<svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor">
					<polygon points="5 3 19 12 5 21 5 3" />
				</svg>
			</button>
		{/if}
		{#if stopwatch.state === 'running'}
			<button
				class="sw__btn"
				onclick={() => stopwatch.pause()}
				title={i18n.t('stopwatch.pauseTitle')}
				aria-label={i18n.t('stopwatch.pauseTitle')}
			>
				<svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor">
					<rect x="6" y="4" width="4" height="16" /><rect x="14" y="4" width="4" height="16" />
				</svg>
			</button>
		{/if}
		{#if stopwatch.state === 'paused'}
			<button
				class="sw__btn primary"
				onclick={() => stopwatch.resume()}
				title={i18n.t('stopwatch.resumeTitle')}
				aria-label={i18n.t('stopwatch.resumeTitle')}
			>
				<svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor">
					<polygon points="5 3 19 12 5 21 5 3" />
				</svg>
			</button>
		{/if}
		{#if stopwatch.state !== 'idle'}
			<button
				class="sw__btn"
				data-testid="stopwatch-edit"
				onclick={onEdit}
				title={i18n.t('timer.edit')}
				aria-label={i18n.t('timer.edit')}
			>
				<svg
					width="13"
					height="13"
					viewBox="0 0 24 24"
					fill="none"
					stroke="currentColor"
					stroke-width="2.2"
					aria-hidden="true"
				>
					<path d="M11 4H4a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7" /><path
						d="M18.5 2.5a2.121 2.121 0 0 1 3 3L12 15l-4 1 1-4 9.5-9.5z"
					/>
				</svg>
			</button>
			<button
				class="sw__btn danger"
				data-testid="stopwatch-stop"
				onclick={onStop}
				title={i18n.t('stopwatch.stopAndBook')}
				aria-label={i18n.t('stopwatch.stopAndBook')}
			>
				<svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor">
					<rect x="3" y="3" width="18" height="18" rx="2" />
				</svg>
			</button>
		{/if}
	</div>

	{#if stopwatch.error}
		<div class="sw__error" role="alert">{stopwatch.error}</div>
	{/if}
</div>

<style>
	.sw__from {
		height: 28px;
		padding: 0 8px;
		margin-right: 2px;
		border: 1px solid var(--line);
		border-radius: var(--r-2);
		background: var(--white, #fff);
		color: var(--wine);
		font-size: 12px;
		font-weight: 600;
		white-space: nowrap;
		cursor: pointer;
	}

	.sw__from:hover {
		background: var(--wine-tint);
	}

	.sw-switch-details {
		width: 100%;
		text-align: left;
		padding: 6px 8px;
		border: none;
		border-radius: var(--r-2);
		background: none;
		font-size: 12px;
		color: var(--slate);
		cursor: pointer;
	}

	.sw-switch-details:hover {
		background: var(--paper-2);
		color: var(--ink);
	}
</style>
