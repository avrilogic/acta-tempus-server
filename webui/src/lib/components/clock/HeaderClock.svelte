<script lang="ts">
	import TaskTimer from './TaskTimer.svelte';
	import PresenceClock from './PresenceClock.svelte';
	import UnresolvedDialog from './UnresolvedDialog.svelte';
	import type { Customer, Project, RecordingMode } from '#lib/types.js';

	/**
	 * The one clock of the header (specs/012 FR-014): the task timer when
	 * working time comes from entries, the Stempeluhr otherwise.
	 */
	let {
		mode,
		projects,
		customers,
		organizationName,
		entries,
		userId,
		onEdit,
		onStart,
		onSwitchDetails,
		onStop
	}: {
		mode: RecordingMode;
		projects: Project[];
		customers: Customer[];
		organizationName: string;
		entries: { userId: string; startedAt: number; durationSec: number }[];
		userId: string | undefined;
		/** Timer dialog: start with a start time when idle, edit otherwise. */
		onEdit: () => void;
		/** Timer dialog in start mode. */
		onStart: () => void;
		onSwitchDetails: (projectId: string | null) => void;
		onStop: () => void;
	} = $props();
</script>

{#if mode === 'clock'}
	<PresenceClock
		{projects}
		{customers}
		{organizationName}
		onStartTask={onStart}
		onEditTask={onEdit}
		onStopTask={onStop}
	/>
{:else}
	<TaskTimer
		{projects}
		{customers}
		{organizationName}
		{entries}
		{userId}
		{onEdit}
		{onSwitchDetails}
		{onStop}
	/>
{/if}
<UnresolvedDialog />
