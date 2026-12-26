<script lang="ts">
	import { untrack } from 'svelte';
	import AppDialog from '#lib/components/AppDialog.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import { DateInput } from '#lib/components/datetime/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import * as Select from '#lib/components/ui/select/index.js';
	import { errorMessage } from '#lib/api.js';
	import {
		deletePersonRecording,
		loadRecording,
		setPersonRecording,
		type Recording
	} from '#lib/calls/worktime.js';
	import { refreshAll } from '#lib/refresh.svelte.js';
	import { i18n } from '#lib/i18n/index.js';
	import type { RecordingMode, WorkAssignmentRow } from '#lib/types.js';
	import { localDateKey } from '#lib/utils.js';

	/**
	 * A member's work-time setting over time (specs/012 US4): from a day on,
	 * a model (or none) and an own mode (or "as model / default"). Optionally a
	 * contract row from that day with the model's values (R12).
	 */
	let {
		member,
		hasContract,
		onClose
	}: {
		member: { id: string; firstName: string; lastName: string };
		hasContract: boolean;
		onClose: () => void;
	} = $props();

	let loaded = $state.raw<Recording | null>(null);

	let validFrom = $state(localDateKey(new Date()));
	let modelId = $state('');
	let mode = $state<RecordingMode | ''>('');
	let createContract = $state(untrack(() => !hasContract));
	let busy = $state(false);
	let failure = $state('');

	/** Makes a change, if there is one, and shows how it is now. */
	async function run(change?: () => Promise<void>) {
		busy = true;
		failure = '';
		try {
			await change?.();
			loaded = await loadRecording(member.id);
			if (change) await refreshAll();
		} catch (err) {
			failure = errorMessage(err, i18n.t('settings.worktime.saveFailed'));
		} finally {
			busy = false;
		}
	}
	$effect(() => {
		void untrack(run);
	});

	const modelItems = $derived.by(() => {
		void i18n.locale;
		return [
			{ value: '', label: i18n.t('recording.noModel') },
			...(loaded?.models ?? []).map((m) => ({ value: m.id, label: m.name }))
		];
	});
	const modeItems = $derived.by(() => {
		void i18n.locale;
		return [
			{ value: '', label: i18n.t('recording.follow') },
			{ value: 'entries', label: i18n.t('recording.mode.entries') },
			{ value: 'clock', label: i18n.t('recording.mode.clock') }
		];
	});
	const labelOf = (items: { value: string; label: string }[], v: string) =>
		items.find((i) => i.value === v)?.label ?? '';

	function since(key: string) {
		return i18n.t('recording.since', { date: i18n.formatDate(new Date(`${key}T00:00:00`)) });
	}

	function describe(row: WorkAssignmentRow) {
		const model = row.modelId ? labelOf(modelItems, row.modelId) : i18n.t('recording.noModel');
		const own = row.mode ? labelOf(modeItems, row.mode) : i18n.t('recording.follow');
		return `${model} · ${own}`;
	}

	const save = () =>
		run(() =>
			setPersonRecording({
				userId: member.id,
				validFrom,
				modelId: modelId || null,
				mode: mode || null,
				createContract: !!modelId && createContract
			})
		);
</script>

<AppDialog
	open={true}
	onOpenChange={(v) => {
		if (!v) onClose();
	}}
	title={i18n.t('recording.person.title', { name: `${member.firstName} ${member.lastName}` })}
	maxWidth="sm:max-w-lg"
	bodyClass="flex flex-col gap-4"
>
	<div data-testid="recording-dialog">
		{#if loaded}
			<p class="today">
				{i18n.t('recording.todayIs', { mode: i18n.t(`recording.mode.${loaded.today.mode}`) })}
			</p>
			<ul class="rows">
				{#each [...loaded.person].sort( (a, b) => a.validFrom.localeCompare(b.validFrom) ) as row (row.id)}
					<li class="rows__row">
						<span class="rows__from">{since(row.validFrom)}</span>
						<span class="rows__what">{describe(row)}</span>
						{#if loaded.editable}
							<button
								type="button"
								class="rows__del"
								disabled={busy}
								aria-label={i18n.t('recording.delete')}
								onclick={() => run(() => deletePersonRecording(row.id))}
							>
								×
							</button>
						{/if}
					</li>
				{:else}
					<li class="rows__row rows__row--empty">{i18n.t('recording.person.empty')}</li>
				{/each}
			</ul>

			{#if loaded.editable}
				<div class="add">
					<div class="field">
						<Label for="recording-from">{i18n.t('recording.validFrom')}</Label>
						<DateInput id="recording-from" bind:value={validFrom} />
					</div>
					<div class="field">
						<Label for="recording-model">{i18n.t('recording.model')}</Label>
						<Select.Root type="single" bind:value={modelId} items={modelItems}>
							<Select.Trigger id="recording-model" class="w-[220px]">
								{labelOf(modelItems, modelId)}
							</Select.Trigger>
							<Select.Content>
								{#each modelItems as item (item.value)}
									<Select.Item value={item.value} label={item.label} />
								{/each}
							</Select.Content>
						</Select.Root>
					</div>
					<div class="field">
						<Label for="recording-mode">{i18n.t('recording.mode')}</Label>
						<Select.Root type="single" bind:value={mode} items={modeItems}>
							<Select.Trigger id="recording-mode" class="w-[220px]">
								{labelOf(modeItems, mode)}
							</Select.Trigger>
							<Select.Content>
								{#each modeItems as item (item.value)}
									<Select.Item value={item.value} label={item.label} />
								{/each}
							</Select.Content>
						</Select.Root>
					</div>
					{#if modelId}
						<label class="check">
							<Checkbox bind:checked={createContract} />
							<span>{i18n.t('recording.createContract')}</span>
						</label>
					{/if}
				</div>
			{/if}
		{/if}
		{#if failure}
			<p class="failure" role="alert">{failure}</p>
		{/if}
	</div>

	{#snippet footer()}
		<Button type="button" variant="outline" onclick={onClose}>{i18n.t('common.close')}</Button>
		{#if loaded?.editable}
			<Button
				type="button"
				disabled={busy || !validFrom}
				onclick={save}
				data-testid="recording-save"
			>
				{i18n.t('recording.add')}
			</Button>
		{/if}
	{/snippet}
</AppDialog>

<style>
	.today {
		margin: 0 0 8px;
		font-size: 12px;
		color: var(--slate);
	}

	.rows {
		list-style: none;
		margin: 0 0 12px;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 4px;
	}

	.rows__row {
		display: flex;
		align-items: center;
		gap: 12px;
		padding: 6px 10px;
		border-radius: var(--r-2);
		background: var(--paper);
		font-size: 13px;
	}

	.rows__row--empty {
		color: var(--mute);
	}

	.rows__from {
		min-width: 120px;
		color: var(--slate);
	}

	.rows__what {
		flex: 1;
		font-weight: 600;
	}

	.rows__del {
		border: none;
		background: none;
		color: var(--mute);
		font-size: 16px;
		cursor: pointer;
	}

	.add {
		display: flex;
		flex-direction: column;
		gap: 12px;
	}

	.check {
		display: flex;
		align-items: center;
		gap: 8px;
		font-size: 13px;
	}

	.failure {
		margin: 8px 0 0;
		font-size: 12px;
		color: var(--danger);
	}
</style>
