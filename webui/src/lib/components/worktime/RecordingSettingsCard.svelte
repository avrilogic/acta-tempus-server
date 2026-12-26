<script lang="ts">
	import ModeTimeline from './ModeTimeline.svelte';
	import WorkModelDialog from './WorkModelDialog.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { errorMessage } from '#lib/api.js';
	import {
		deleteDefaultMode,
		listModels,
		loadRecording,
		setDefaultMode,
		type Recording
	} from '#lib/calls/worktime.js';
	import { browserQuery, refreshAll } from '#lib/refresh.svelte.js';
	import { formatWorkDays } from '#lib/leave/format.js';
	import { i18n } from '#lib/i18n/index.js';
	import type { WorkModel } from '#lib/types.js';

	/**
	 * How the organisation records working time (specs/012 US4): its default
	 * from a day on, and in team organisations the work-time models. In a
	 * personal organisation the default is the owner's own mode.
	 */
	let { personal = false, orgWorkDays }: { personal?: boolean; orgWorkDays: number[] } = $props();

	let recording = $state.raw<Recording | null>(null);
	let models = $state.raw<WorkModel[] | null>(null);
	/** The model whose dialog is open. */
	let editingId = $state<string | null>(null);
	const editing = $derived(models?.find((m) => m.id === editingId) ?? null);
	let creating = $state(false);
	let failure = $state('');

	async function run(op: () => Promise<unknown>) {
		failure = '';
		try {
			await op();
		} catch (err) {
			failure = errorMessage(err, i18n.t('settings.worktime.saveFailed'));
		}
	}
	const change = (op: () => Promise<void>) => run(() => op().then(refreshAll));

	// Again after every change; the last state stays until the new one is here.
	$effect(() => {
		const loading = browserQuery(() =>
			Promise.all([loadRecording(), personal ? null : listModels()])
		);
		void run(async () => {
			[recording, models] = await loading;
		});
	});
</script>

<div class="card" data-testid="recording-settings">
	<div class="card__hd">
		<div>
			<h3 class="card__title">{i18n.t('recording.title')}</h3>
			<p class="card__sub">{i18n.t('recording.subtitle')}</p>
		</div>
	</div>

	<div class="block" data-testid="recording-default">
		<div class="block__label">{i18n.t('recording.default')}</div>
		{#if recording}
			<ModeTimeline
				rows={recording.organisation}
				idPrefix="recording-default"
				editable={recording.defaultEditable}
				onAdd={(validFrom, mode) => change(() => setDefaultMode(validFrom, mode))}
				onDelete={(id) => change(() => deleteDefaultMode(id))}
			/>
		{/if}
	</div>

	{#if !personal}
		<div class="block">
			<div class="block__head">
				<div>
					<div class="block__label">{i18n.t('models.title')}</div>
					<p class="block__sub">{i18n.t('models.subtitle')}</p>
				</div>
				<Button
					type="button"
					variant="outline"
					size="sm"
					data-testid="model-create"
					onclick={() => (creating = true)}
				>
					{i18n.t('models.create')}
				</Button>
			</div>
			{#if models}
				{#if models.length === 0}
					<p class="empty">{i18n.t('models.empty')}</p>
				{:else}
					<table class="models table">
						<thead>
							<tr>
								<th>{i18n.t('models.name')}</th>
								<th>{i18n.t('recording.mode')}</th>
								<th class="num">{i18n.t('models.weeklyHours')}</th>
								<th>{i18n.t('models.workDays')}</th>
								<th class="num">{i18n.t('models.leaveDays')}</th>
								<th class="num"></th>
							</tr>
						</thead>
						<tbody>
							{#each models as model (model.id)}
								<tr data-testid="model-row" data-name={model.name}>
									<td>
										<button type="button" class="link" onclick={() => (editingId = model.id)}>
											{model.name}
										</button>
									</td>
									<td>{i18n.t(`recording.mode.${model.mode}`)}</td>
									<td class="num font-mono">{model.weeklyHours ?? '—'}</td>
									<td>
										{model.workDays
											? formatWorkDays(model.workDays, i18n.locale)
											: i18n.t('models.orgValue')}
									</td>
									<td class="num font-mono">{model.leaveDays ?? '—'}</td>
									<td class="num">{i18n.t('models.people', { n: model.people })}</td>
								</tr>
							{/each}
						</tbody>
					</table>
				{/if}
			{/if}
		</div>
	{/if}

	{#if failure}
		<p class="failure" role="alert">{failure}</p>
	{/if}
</div>

{#if creating || editing}
	<WorkModelDialog
		model={editing}
		{orgWorkDays}
		onClose={() => {
			creating = false;
			editingId = null;
		}}
	/>
{/if}

<style>
	.block {
		margin-top: 16px;
	}

	.block__head {
		display: flex;
		align-items: flex-start;
		justify-content: space-between;
		gap: 12px;
		margin-bottom: 8px;
	}

	.block__label {
		font-size: 12px;
		font-weight: 700;
		color: var(--ink);
		margin-bottom: 6px;
	}

	.block__sub {
		margin: 0;
		font-size: 12px;
		color: var(--slate);
	}

	.empty {
		font-size: 13px;
		color: var(--mute);
	}

	.models .num {
		text-align: right;
	}

	.models td {
		white-space: nowrap;
	}

	.link {
		border: none;
		background: none;
		padding: 0;
		font: inherit;
		font-weight: 600;
		color: var(--wine);
		cursor: pointer;
	}

	.failure {
		margin-top: 8px;
		font-size: 12px;
		color: var(--danger);
	}
</style>
