<script lang="ts">
	import { untrack } from 'svelte';
	import AppDialog from '#lib/components/AppDialog.svelte';
	import ContractLeaveFields from '#lib/components/leave/ContractLeaveFields.svelte';
	import ModeTimeline from './ModeTimeline.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import * as Select from '#lib/components/ui/select/index.js';
	import { confirmDialog } from '#lib/confirm.svelte.js';
	import { errorMessage } from '#lib/api.js';
	import {
		createModel,
		deleteModel,
		deleteModelMode,
		setModelMode,
		updateModel
	} from '#lib/calls/worktime.js';
	import { refreshAll } from '#lib/refresh.svelte.js';
	import { i18n } from '#lib/i18n/index.js';
	import type { RecordingMode, WorkModel } from '#lib/types.js';

	/**
	 * Creates or edits a work-time model (specs/012 Q1): name, recording mode
	 * (a timeline once it exists), and the defaults new contract rows start
	 * with. Existing contracts never change with the model (FR-018).
	 */
	let {
		model,
		orgWorkDays,
		onClose
	}: {
		/** null: a new model. */
		model: WorkModel | null;
		orgWorkDays: number[];
		onClose: () => void;
	} = $props();

	const editing = untrack(() => model !== null);
	let name = $state(untrack(() => model?.name ?? ''));
	let mode = $state<RecordingMode>(untrack(() => model?.mode ?? 'entries'));
	let hoursText = $state(untrack(() => (model?.weeklyHours ?? '') + ''));
	let workDays = $state<number[]>(untrack(() => model?.workDays ?? [...orgWorkDays]));
	let leaveDays = $state<number | null>(untrack(() => model?.leaveDays ?? null));
	let busy = $state(false);
	let failure = $state('');

	const modeItems = $derived.by(() => {
		void i18n.locale;
		return [
			{ value: 'entries', label: i18n.t('recording.mode.entries') },
			{ value: 'clock', label: i18n.t('recording.mode.clock') }
		];
	});

	const sameDays = (a: number[], b: number[]) =>
		a.length === b.length && [...a].sort().every((d, i) => d === [...b].sort()[i]);

	function hours(): number | null {
		const n = Number(hoursText.replace(',', '.'));
		return hoursText.trim() === '' || Number.isNaN(n) ? null : n;
	}

	/** Makes the change and shows it; says why when it is refused. */
	async function change(op: () => Promise<void>): Promise<boolean> {
		busy = true;
		failure = '';
		try {
			await op();
			await refreshAll();
			return true;
		} catch (err) {
			failure = errorMessage(err, i18n.t('settings.worktime.saveFailed'));
			return false;
		} finally {
			busy = false;
		}
	}

	async function save() {
		const id = model?.id;
		const fields = {
			name: name.trim(),
			weeklyHours: hours(),
			workDays: sameDays(workDays, orgWorkDays) ? null : workDays,
			leaveDays
		};
		if (await change(() => (id ? updateModel(id, fields) : createModel(fields, mode)))) onClose();
	}

	async function remove(id: string) {
		if (!(await confirmDialog({ title: i18n.t('models.delete') }))) return;
		if (await change(() => deleteModel(id))) onClose();
	}
</script>

<AppDialog
	open={true}
	onOpenChange={(v) => {
		if (!v) onClose();
	}}
	title={editing ? i18n.t('models.edit') : i18n.t('models.create')}
	maxWidth="sm:max-w-lg"
	bodyClass="flex flex-col gap-4"
>
	<div class="field">
		<Label for="model-name">{i18n.t('models.name')}</Label>
		<Input id="model-name" bind:value={name} maxlength={80} />
	</div>

	{#if model}
		<div class="field">
			<Label>{i18n.t('models.modes')}</Label>
			<ModeTimeline
				rows={model.modes}
				idPrefix="model-mode"
				canDeleteLast={false}
				onAdd={(validFrom, next) => change(() => setModelMode(model.id, validFrom, next))}
				onDelete={(id) => change(() => deleteModelMode(id))}
			/>
		</div>
	{:else}
		<div class="field">
			<Label for="model-mode">{i18n.t('recording.mode')}</Label>
			<Select.Root type="single" bind:value={mode} items={modeItems}>
				<Select.Trigger id="model-mode" class="w-[220px]">
					{modeItems.find((i) => i.value === mode)?.label}
				</Select.Trigger>
				<Select.Content>
					{#each modeItems as item (item.value)}
						<Select.Item value={item.value} label={item.label} />
					{/each}
				</Select.Content>
			</Select.Root>
		</div>
	{/if}

	<p class="hint">{i18n.t('models.defaultsHint')}</p>
	<div class="field">
		<Label for="model-hours">{i18n.t('models.weeklyHours')}</Label>
		<Input
			id="model-hours"
			class="w-24 font-mono"
			inputmode="decimal"
			placeholder={i18n.t('models.orgValue')}
			bind:value={hoursText}
		/>
	</div>
	<ContractLeaveFields bind:leaveDays bind:workDays idPrefix="model" />

	{#if failure}
		<p class="failure" role="alert">{failure}</p>
	{/if}

	{#snippet footer()}
		{#if model}
			<Button
				type="button"
				variant="outline"
				class="mr-auto border-transparent text-[var(--danger)]"
				disabled={busy}
				onclick={() => remove(model.id)}
			>
				{i18n.t('models.delete')}
			</Button>
		{/if}
		<Button type="button" variant="outline" onclick={onClose}>{i18n.t('common.cancel')}</Button>
		<Button
			type="button"
			disabled={busy || name.trim() === ''}
			onclick={save}
			data-testid="model-save"
		>
			{i18n.t('common.save')}
		</Button>
	{/snippet}
</AppDialog>

<style>
	.hint {
		margin: 0;
		font-size: 12px;
		color: var(--slate);
	}

	.failure {
		margin: 0;
		font-size: 12px;
		color: var(--danger);
	}
</style>
