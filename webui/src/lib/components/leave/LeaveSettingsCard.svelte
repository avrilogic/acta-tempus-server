<script lang="ts">
	// refreshAll also reloads the leave balance card (a browserQuery).
	import { refreshAll } from '#lib/refresh.svelte.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import * as Select from '#lib/components/ui/select/index.js';
	import { i18n } from '#lib/i18n/index.js';
	import { errorMessage } from '#lib/api.js';
	import { updateLeaveSettings, type LeaveSettings } from '#lib/calls/leave.js';

	/**
	 * Leave settings of the organisation (specs/010 FR-016, FR-022): default
	 * leave days, approval, carry-over deadline. A personal organisation only
	 * sets the deadline.
	 */
	let {
		settings,
		personal = false
	}: {
		settings: LeaveSettings;
		personal?: boolean;
	} = $props();

	const PRESETS = ['03-31', '06-30', ''];

	let approval = $state(true);
	let deadline = $state('03-31');
	let custom = $state('');
	let defaultDays = $state<number | null>(null);
	let busy = $state(false);
	let saved = $state(false);
	let failure = $state('');

	$effect(() => {
		approval = settings.leaveApproval;
		const until = settings.leaveCarryoverUntil;
		deadline = PRESETS.includes(until) ? until : 'custom';
		custom = PRESETS.includes(until) ? '' : until;
		defaultDays = settings.defaultLeaveDays;
	});

	const deadlineItems = $derived.by(() => {
		void i18n.locale;
		return [
			{ value: '03-31', label: i18n.t('leaveSettings.carryover.march') },
			{ value: '06-30', label: i18n.t('leaveSettings.carryover.june') },
			{ value: '', label: i18n.t('leaveSettings.carryover.none') },
			{ value: 'custom', label: i18n.t('leaveSettings.carryover.custom') }
		];
	});
	const deadlineLabel = $derived(deadlineItems.find((i) => i.value === deadline)?.label ?? '');

	async function save() {
		busy = true;
		failure = '';
		try {
			// An empty number field binds null: no proposal for new contracts.
			const days =
				typeof defaultDays === 'number' && !Number.isNaN(defaultDays) ? defaultDays : null;
			await updateLeaveSettings({
				leaveCarryoverUntil: deadline === 'custom' ? custom.trim() : deadline,
				...(personal ? {} : { leaveApproval: approval, defaultLeaveDays: days })
			});
			await refreshAll();
			saved = true;
			setTimeout(() => (saved = false), 2000);
		} catch (err) {
			failure = errorMessage(err, i18n.t('settings.worktime.saveFailed'));
		} finally {
			busy = false;
		}
	}
</script>

<div class="card" data-testid="leave-settings">
	<div class="card__hd">
		<div>
			<h3 class="card__title">{i18n.t('leaveSettings.title')}</h3>
			<p class="card__sub">
				{personal ? i18n.t('leaveSettings.subPersonal') : i18n.t('leaveSettings.sub')}
			</p>
		</div>
	</div>
	<div class="form-stack">
		{#if !personal}
			<div class="field">
				<Label for="leave-default-days">{i18n.t('leaveSettings.defaultDays')}</Label>
				<Input
					id="leave-default-days"
					type="number"
					min="0"
					max="366"
					step="0.5"
					class="w-24 font-mono"
					bind:value={defaultDays}
				/>
			</div>
			<label class="check">
				<Checkbox bind:checked={approval} />
				<span>
					{i18n.t('leaveSettings.approval')}
					<span class="hint">{i18n.t('leaveSettings.approvalHint')}</span>
				</span>
			</label>
		{/if}
		<div class="field">
			<Label for="leave-deadline">{i18n.t('leaveSettings.carryover')}</Label>
			<div class="row">
				<Select.Root type="single" bind:value={deadline} items={deadlineItems}>
					<Select.Trigger id="leave-deadline" class="w-[220px]">{deadlineLabel}</Select.Trigger>
					<Select.Content>
						{#each deadlineItems as item (item.value)}
							<Select.Item value={item.value} label={item.label} />
						{/each}
					</Select.Content>
				</Select.Root>
				{#if deadline === 'custom'}
					<Input
						class="w-24 font-mono"
						bind:value={custom}
						placeholder="09-30"
						aria-label={i18n.t('leaveSettings.customHint')}
					/>
				{/if}
			</div>
		</div>
		{#if failure}
			<p class="error" role="alert">{failure}</p>
		{/if}
		<div class="actions">
			<Button type="button" onclick={save} disabled={busy}>
				{busy ? i18n.t('settings.worktime.saving') : i18n.t('common.save')}
			</Button>
			{#if saved}
				<span class="saved">✓ {i18n.t('settings.saved')}</span>
			{/if}
		</div>
	</div>
</div>

<style>
	.check {
		display: flex;
		gap: 8px;
		align-items: flex-start;
		font-size: 13px;
	}

	.hint {
		display: block;
		font-size: 12px;
		color: var(--slate);
	}

	.row {
		display: flex;
		gap: 8px;
		align-items: center;
	}

	.error {
		color: var(--danger);
		font-size: 12px;
		margin: 0;
	}

	.actions {
		display: flex;
		align-items: center;
		gap: 10px;
	}

	.saved {
		font-size: 12px;
		color: var(--success);
		font-weight: 600;
	}
</style>
