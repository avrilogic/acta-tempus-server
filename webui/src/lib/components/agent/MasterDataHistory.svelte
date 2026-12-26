<script lang="ts">
	import { toast } from 'svelte-sonner';
	import { Button } from '#lib/components/ui/button/index.js';
	import { errorMessage } from '#lib/api.js';
	import {
		masterDataHistory,
		revertMasterData,
		type MasterDataChange,
		type MasterDataKind
	} from '#lib/calls/master-data.js';
	import { refreshAll } from '#lib/refresh.svelte.js';
	import { i18n } from '#lib/i18n/index.js';

	/**
	 * The history of a customer, project or activity in its edit dialog
	 * (specs/015 contracts/ui.md): who changed what and when, newest first; an
	 * agent's change can be taken back while the row is as it left it.
	 * Collapsed unless an agent changed the row.
	 */
	let {
		entity,
		id,
		names = {},
		canRevert = false,
		onRestored
	}: {
		entity: MasterDataKind;
		id: string;
		/** Names for customer and person ids in the snapshots. */
		names?: Record<string, string>;
		/** The person manages this kind of row. */
		canRevert?: boolean;
		/** After an undo the dialog's fields are stale: the caller closes it. */
		onRestored?: () => void;
	} = $props();

	const FIELDS: Record<MasterDataKind, string[]> = {
		customer: ['name', 'shortName', 'city', 'color'],
		project: ['title', 'customerId', 'status', 'budgetHours', 'billable', 'lead', 'description'],
		activity: ['name', 'color']
	};

	let rows = $state.raw<MasterDataChange[]>([]);
	let expanded = $state(false);
	let busy = $state<string | null>(null);

	const isAgent = (via: string) => via.startsWith('mcp/');

	async function load(first = false) {
		try {
			rows = await masterDataHistory(entity, id);
			if (first) expanded = rows.some((r) => isAgent(r.via));
		} catch {
			rows = [];
		}
	}

	$effect(() => {
		void id;
		load(true);
	});

	function when(at: number): string {
		const d = new Date(at);
		return `${i18n.formatDate(d)} ${i18n.formatTime(d)}`;
	}

	function who(row: MasterDataChange): string {
		if (isAgent(row.via)) {
			return i18n.t('agent.history.agent', { name: row.keyName ?? row.via.slice(4) });
		}
		return row.actorName ?? i18n.t('agent.history.app');
	}

	function show(field: string, value: unknown): string {
		if (value === null || value === undefined || value === '') return i18n.t('agent.history.blank');
		if (field === 'customerId' || field === 'lead') return names[String(value)] ?? String(value);
		if (field === 'status') return i18n.t(`projects.status.${value}`);
		if (field === 'billable') return i18n.t(value ? 'agent.history.yes' : 'agent.history.no');
		if (field === 'budgetHours') return `${Number(value).toLocaleString(i18n.locale)} h`;
		const text = String(value).trim();
		return field === 'description' || field === 'name' || field === 'title'
			? `„${text.length > 80 ? `${text.slice(0, 79)}…` : text}“`
			: text;
	}

	function what(row: MasterDataChange): string[] {
		let lines: string[];
		if (row.kind === 'created') lines = [i18n.t('agent.history.created')];
		else if (row.kind === 'deleted') lines = [i18n.t('agent.history.deleted')];
		else {
			const before: Record<string, unknown> = { ...row.before };
			const after: Record<string, unknown> = { ...row.after };
			lines = FIELDS[entity]
				.filter((f) => (before[f] ?? null) !== (after[f] ?? null))
				.map(
					(f) => `${i18n.t(`md.history.field.${f}`)}: ${show(f, before[f])} → ${show(f, after[f])}`
				);
		}
		if (lines.length === 0) lines.push(i18n.t('agent.history.noChange'));
		return row.revertOf ? [i18n.t('agent.history.reverted'), ...lines] : lines;
	}

	async function restore(row: MasterDataChange) {
		busy = row.operationId;
		try {
			await revertMasterData(row.operationId);
			toast.success(i18n.t('md.history.reverted'));
			await refreshAll();
			onRestored?.();
		} catch (err) {
			toast.error(errorMessage(err, i18n.t('md.history.failed')));
			await load();
		} finally {
			busy = null;
		}
	}
</script>

{#if rows.length > 0}
	<div class="history" data-testid="md-history">
		<div class="history__head">
			<span class="field-label">{i18n.t('agent.history.title')}</span>
			<button
				type="button"
				class="history__toggle"
				aria-expanded={expanded}
				onclick={() => (expanded = !expanded)}
				data-testid="md-history-toggle"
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
						data-testid="md-history-row"
						data-op={row.operationId}
					>
						<div class="history__text">
							<div class="history__meta">{when(row.at)} · {who(row)}</div>
							{#each what(row) as line, i (i)}
								<div class="history__line">{line}</div>
							{/each}
						</div>
						{#if row.revertible && canRevert}
							<Button
								type="button"
								size="sm"
								variant="outline"
								disabled={busy !== null}
								title={i18n.t('md.history.revertTitle')}
								onclick={() => restore(row)}
								data-testid="md-history-revert"
							>
								{i18n.t('md.history.revert')}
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
