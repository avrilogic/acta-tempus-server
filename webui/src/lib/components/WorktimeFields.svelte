<script lang="ts">
	import * as Form from '#lib/components/ui/form/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import { i18n } from '#lib/i18n/index.js';
	import { isoWeekdayLabels } from '#lib/leave/format.js';
	import type { SuperFormData } from 'sveltekit-superforms/client';
	import type { WorktimeSettings } from '#lib/schemas/worktime.js';
	import type { FsSuperForm } from 'formsnap';

	let {
		form: worktimeForm,
		formData,
		weeklyId = 'weekly-h',
		hideWeeklyHours = false
	}: {
		form: FsSuperForm<WorktimeSettings>;
		formData: SuperFormData<WorktimeSettings>;
		weeklyId?: string;
		hideWeeklyHours?: boolean;
	} = $props();

	const ISO_DAYS = [1, 2, 3, 4, 5, 6, 7];
	const dayLabels = $derived(isoWeekdayLabels(i18n.locale));
	const hoursPerDay = $derived($formData.weeklyHoursTarget / ($formData.workDays.length || 5));

	function toggleDay(iso: number) {
		worktimeForm.form.update((data) => {
			const days = data.workDays;
			if (days.includes(iso)) {
				if (days.length <= 1) return data;
				return { ...data, workDays: days.filter((d) => d !== iso) };
			}
			return { ...data, workDays: [...days, iso].sort() };
		});
	}
</script>

{#if !hideWeeklyHours}
	<Form.Field form={worktimeForm} name="weeklyHoursTarget">
		<Form.Control>
			{#snippet children({ props })}
				<Form.Label for={weeklyId}>{i18n.t('worktime.fields.hoursPerWeek')}</Form.Label>
				<div class="weekly-row">
					<Input
						{...props}
						id={weeklyId}
						type="number"
						min="1"
						max="168"
						step="0.5"
						bind:value={$formData.weeklyHoursTarget}
						class="w-24"
					/>
					<span class="weekly-hint">
						{i18n.t('worktime.fields.hoursPerDay', { h: i18n.formatNumber(hoursPerDay, 1) })}
					</span>
				</div>
			{/snippet}
		</Form.Control>
		<Form.FieldErrors />
	</Form.Field>
{/if}

<Form.Field form={worktimeForm} name="workDays">
	<Label>{i18n.t('contracts.workDays')}</Label>
	<div class="day-grid" role="group" aria-label={i18n.t('contracts.workDays')}>
		{#each ISO_DAYS as iso (iso)}
			<button
				type="button"
				class={['day-btn', { 'day-btn--active': $formData.workDays.includes(iso) }]}
				onclick={() => toggleDay(iso)}
			>
				{dayLabels[iso]}
			</button>
		{/each}
	</div>
	<p class="field-hint">
		{i18n.t('worktime.fields.daysSelected', { n: $formData.workDays.length })}
	</p>
	<Form.FieldErrors />
</Form.Field>

<style>
	.weekly-row {
		display: flex;
		align-items: center;
		gap: 10px;
		flex-wrap: wrap;
	}

	.weekly-hint {
		font-size: 13px;
		color: var(--slate, rgba(255, 255, 255, 0.45));
	}

	.day-grid {
		display: flex;
		gap: 6px;
		flex-wrap: wrap;
	}

	.day-btn {
		width: 38px;
		height: 38px;
		border-radius: var(--r-2, 6px);
		border: 1px solid var(--line, rgba(255, 255, 255, 0.1));
		background: transparent;
		color: var(--slate, rgba(255, 255, 255, 0.45));
		font-size: 12px;
		font-weight: 700;
		cursor: pointer;
		transition: all 100ms;
	}

	.day-btn--active {
		border-color: var(--wine, #2b6cb0);
		background: var(--wine, #2b6cb0);
		color: #fff;
	}

	.field-hint {
		color: var(--slate, rgba(255, 255, 255, 0.35));
		font-size: 12px;
		margin-top: 6px;
	}
</style>
