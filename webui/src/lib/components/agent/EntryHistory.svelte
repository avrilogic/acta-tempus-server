<script lang="ts">
	import { toast } from 'svelte-sonner';
	import { Button } from '#lib/components/ui/button/index.js';
	import { errorMessage } from '#lib/api.js';
	import {
		entryHistory,
		revertOperation,
		type EntryChange,
		type EntrySnapshot
	} from '#lib/calls/entries.js';
	import { refreshAll } from '#lib/refresh.svelte.js';
	import { i18n } from '#lib/i18n/index.js';
	import { formatHM } from '#lib/utils.js';
	import type { Activity, Project } from '#lib/types.js';

	/**
	 * The history of one entry in its dialog (specs/013 US5, contracts/ui.md):
	 * who changed what and when, newest first; an agent's change can be taken
	 * back while nobody changed the entries since. Collapsed unless an agent
	 * changed the entry or the menu asked for it.
	 */
	let {
		entryId,
		projects,
		activities,
		open = false,
		onRestored
	}: {
		entryId: string;
		projects: Project[];
		activities: Activity[];
		/** Opened from the entry menu's "Verlauf". */
		open?: boolean;
		/** After a restore the dialog's fields are stale: the caller closes it. */
		onRestored?: () => void;
	} = $props();

	let rows = $state<EntryChange[] | null>(null);
	let expanded = $state(false);
	let busy = $state<string | null>(null);

	const isAgent = (via: string) => via.startsWith('mcp/');

	async function load(first = false) {
		try {
			const changes = await entryHistory(entryId);
			rows = changes;
			if (first) expanded = open || changes.some((r) => isAgent(r.via));
		} catch {
			rows = [];
		}
	}

	$effect(() => {
		void entryId;
		load(true);
	});

	function when(at: number): string {
		const d = new Date(at);
		return `${i18n.formatDate(d)} ${i18n.formatTime(d)}`;
	}

	function who(row: EntryChange): string {
		if (isAgent(row.via)) {
			return i18n.t('agent.history.agent', { name: row.keyName ?? row.via.slice(4) });
		}
		if (row.via === 'timer') return i18n.t('agent.history.timer');
		return row.actorName ?? i18n.t('agent.history.app');
	}

	function quote(text: string): string {
		const t = text.trim();
		if (!t) return i18n.t('agent.history.blank');
		return `„${t.length > 80 ? `${t.slice(0, 79)}…` : t}“`;
	}

	const projectName = (id: string) => projects.find((p) => p.id === id)?.title ?? id;
	const activityName = (id: string | null) =>
		id ? (activities.find((a) => a.id === id)?.name ?? id) : i18n.t('agent.history.blank');
	const yesNo = (b: boolean) => i18n.t(b ? 'agent.history.yes' : 'agent.history.no');

	/** What changed between two states, one line per field. */
	function diff(before: EntrySnapshot, after: EntrySnapshot): string[] {
		const lines: string[] = [];
		const field = (key: string) => i18n.t(`agent.history.field.${key}`);
		if (before.description !== after.description) {
			lines.push(
				`${field('description')}: ${quote(before.description)} → ${quote(after.description)}`
			);
		}
		if (before.projectId !== after.projectId) {
			lines.push(
				`${field('project')}: ${projectName(before.projectId)} → ${projectName(after.projectId)}`
			);
		}
		if (before.activityId !== after.activityId) {
			lines.push(
				`${field('activity')}: ${activityName(before.activityId)} → ${activityName(after.activityId)}`
			);
		}
		if (before.startedAt !== after.startedAt) {
			lines.push(`${field('start')}: ${when(before.startedAt)} → ${when(after.startedAt)}`);
		}
		if (before.durationSec !== after.durationSec) {
			lines.push(
				`${field('duration')}: ${formatHM(before.durationSec)} → ${formatHM(after.durationSec)}`
			);
		}
		if (before.billable !== after.billable) {
			lines.push(`${field('billable')}: ${yesNo(before.billable)} → ${yesNo(after.billable)}`);
		}
		if (before.transferred !== after.transferred) {
			lines.push(
				`${field('transferred')}: ${yesNo(before.transferred)} → ${yesNo(after.transferred)}`
			);
		}
		return lines;
	}

	function what(row: EntryChange): string[] {
		const lines =
			row.kind === 'created'
				? [i18n.t('agent.history.created')]
				: row.kind === 'deleted'
					? [i18n.t('agent.history.deleted')]
					: row.before && row.after
						? diff(row.before, row.after)
						: [];
		if (lines.length === 0) lines.push(i18n.t('agent.history.noChange'));
		return row.revertOf ? [i18n.t('agent.history.reverted'), ...lines] : lines;
	}

	async function restore(row: EntryChange) {
		busy = row.operationId;
		try {
			const { changedSince } = await revertOperation(row.operationId);
			if (changedSince.length > 0) {
				await load();
				const later = rows?.find((r) => r.seq > row.seq && r.operationId !== row.operationId);
				toast.error(
					changedSince.includes(entryId) && later
						? i18n.t('agent.history.changedSince', { who: who(later), at: when(later.at) })
						: i18n.t('agent.history.changedSinceOther', { count: changedSince.length })
				);
				return;
			}
			toast.success(i18n.t('agent.history.restored'));
			await refreshAll();
			onRestored?.();
		} catch (err) {
			toast.error(errorMessage(err, i18n.t('agent.history.failed')));
		} finally {
			busy = null;
		}
	}
</script>

{#if rows && rows.length > 0}
	<div class="history" data-testid="entry-history">
		<div class="history__head">
			<span class="field-label">{i18n.t('agent.history.title')}</span>
			<button
				type="button"
				class="history__toggle"
				aria-expanded={expanded}
				onclick={() => (expanded = !expanded)}
				data-testid="entry-history-toggle"
			>
				{expanded ? i18n.t('agent.history.hide') : i18n.t('agent.history.show')}
				<span class="history__count">{rows.length}</span>
			</button>
		</div>
		{#if expanded}
			<ol class="history__list">
				{#each rows as row (row.seq)}
					<li
						class={['history__row', { 'history__row--agent': isAgent(row.via) }]}
						data-testid="entry-history-row"
						data-op={row.operationId}
					>
						<div class="history__text">
							<div class="history__meta">{when(row.at)} · {who(row)}</div>
							{#each what(row) as line, i (i)}
								<div class="history__line">{line}</div>
							{/each}
						</div>
						{#if row.revertible}
							<Button
								type="button"
								size="sm"
								variant="outline"
								disabled={busy !== null}
								title={i18n.t('agent.history.restoreTitle')}
								onclick={() => restore(row)}
								data-testid="entry-history-restore"
							>
								{i18n.t('agent.history.restore')}
							</Button>
						{/if}
					</li>
				{/each}
			</ol>
		{/if}
	</div>
{/if}

<style>
	.history {
		display: flex;
		flex-direction: column;
		gap: 6px;
	}
	.history__head {
		display: flex;
		align-items: center;
		justify-content: space-between;
	}
	.history__toggle {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		font-size: 12px;
		color: var(--slate);
		background: none;
		border: none;
		cursor: pointer;
		padding: 0;
	}
	.history__toggle:hover {
		color: var(--ink);
	}
	.history__count {
		font-size: 11px;
		padding: 0 6px;
		border-radius: 8px;
		background: var(--paper-2, #f1efe9);
	}
	.history__list {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 4px;
		max-height: 220px;
		overflow-y: auto;
	}
	.history__row {
		display: flex;
		align-items: flex-start;
		gap: 10px;
		padding: 6px 8px;
		border-radius: var(--r-2, 6px);
		border: 1px solid var(--line);
		font-size: 12px;
		color: var(--ink);
	}
	.history__row--agent {
		border-color: color-mix(in srgb, var(--wine, #6b2c3e) 25%, var(--line));
	}
	.history__text {
		flex: 1;
		min-width: 0;
	}
	.history__meta {
		color: var(--slate);
		margin-bottom: 2px;
	}
	.history__line {
		overflow-wrap: anywhere;
	}
</style>
