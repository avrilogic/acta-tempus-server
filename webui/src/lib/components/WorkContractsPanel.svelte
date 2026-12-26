<script lang="ts">
	// refreshAll also reloads the leave balance card (a browserQuery).
	import { refreshAll } from '#lib/refresh.svelte.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { DateInput } from '#lib/components/datetime/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import type { WorkTimeContract } from '#lib/types.js';
	import { i18n } from '#lib/i18n/index.js';
	import { errorMessage } from '#lib/api.js';
	import { setPreviousEmployer } from '#lib/calls/leave.js';
	import { contractDefaults, deleteContract, saveContract } from '#lib/calls/worktime.js';
	import ContractLeaveFields from '#lib/components/leave/ContractLeaveFields.svelte';
	import PreviousEmployerField from '#lib/components/leave/PreviousEmployerField.svelte';
	import { startsEmploymentMidYear } from '#lib/leave/entitlement.js';
	import { localDateKey } from '#lib/utils.js';
	import { formatDays, formatWorkDays } from '#lib/leave/format.js';

	let {
		contracts,
		orgDefaultHours = 40,
		orgWorkDays = [1, 2, 3, 4, 5],
		defaultLeaveDays = null,
		readOnly = false,
		personal = false
	}: {
		contracts: WorkTimeContract[];
		orgDefaultHours?: number;
		orgWorkDays?: number[];
		/** The organisation's proposal for new contracts (specs/010). */
		defaultLeaveDays?: number | null;
		/** Team members see their contracts; admins keep them (specs/010 D9). */
		readOnly?: boolean;
		/** Personal organisation: an employer per row (FR-019). */
		personal?: boolean;
	} = $props();

	let newContractDate = $state('');
	let newContractHours = $state(40);
	let newContractNote = $state('');
	let newLeaveDays = $state<number | null>(null);
	let newWorkDays = $state<number[]>([1, 2, 3, 4, 5]);
	let newEmployer = $state('');
	let addingContract = $state(false);
	let busyId = $state<string | null>(null);
	let saveError = $state('');
	/** § 6 BUrlG: leave granted elsewhere in the year of a new employment (specs/010 D10). */
	let previousDays = $state<number | null>(null);

	const sameDays = (a: number[], b: number[]) =>
		a.length === b.length && [...a].sort().every((d, i) => d === [...b].sort()[i]);

	function fmtDate(ms: number) {
		return new Date(ms).toLocaleDateString('de-DE', {
			day: '2-digit',
			month: '2-digit',
			year: 'numeric'
		});
	}

	/** Valid today; the rows come by their first day. */
	const active = $derived(contracts.findLast((c) => c.validFrom <= Date.now()) ?? null);

	const startsEmployment = $derived(
		!readOnly &&
			/^\d{4}-\d{2}-\d{2}$/.test(newContractDate) &&
			startsEmploymentMidYear(
				contracts.map((c) => ({
					validFrom: localDateKey(new Date(c.validFrom)),
					weeklyHours: c.weeklyHoursTarget,
					employer: c.employer
				})),
				{
					validFrom: newContractDate,
					weeklyHours: newContractHours,
					employer: personal ? newEmployer : ''
				}
			)
	);

	const currentPrefix = $derived(i18n.t('contracts.currentNone').split(':')[0] + ':');

	const hintSuffix = $derived.by(() => {
		if (active) {
			const status =
				active.weeklyHoursTarget === 0
					? i18n.t('contracts.exit')
					: `${active.weeklyHoursTarget} ${i18n.t('contracts.hoursWeek')}`;
			return ` ${currentPrefix}${status} (${i18n.t('contracts.col.validFrom')} ${fmtDate(active.validFrom)}).`;
		}
		return ` ${i18n.t('contracts.currentNone')}`;
	});

	// A new row starts from the current one: hours, leave days, working days, employer.
	$effect(() => {
		const current = active;
		newContractHours =
			current && current.weeklyHoursTarget > 0 ? current.weeklyHoursTarget : orgDefaultHours;
		newLeaveDays = current ? current.leaveDaysPerYear : defaultLeaveDays;
		newWorkDays = current?.workDays ?? [...orgWorkDays];
		newEmployer = current?.employer ?? '';
	});

	// A picked day: the model's defaults for a newly assigned person, else as
	// above (specs/012 R12, FR-018). Read-only panels do not ask.
	let defaultsRequest = 0;
	$effect(() => {
		const validFrom = newContractDate;
		if (readOnly || !/^\d{4}-\d{2}-\d{2}$/.test(validFrom)) return;
		const mine = ++defaultsRequest;
		void contractDefaults(validFrom)
			.then((d) => {
				// Only a model adds something; current row and organisation are set above.
				if (mine !== defaultsRequest || d.source !== 'model') return;
				newContractHours = d.weeklyHours;
				newLeaveDays = d.leaveDays;
				newWorkDays = d.workDays ?? [...orgWorkDays];
			})
			.catch(() => {});
	});

	async function saveNewContract() {
		if (!newContractDate) return;
		addingContract = true;
		saveError = '';
		try {
			await saveContract({
				validFrom: newContractDate,
				weeklyHoursTarget: newContractHours,
				note: newContractNote,
				leaveDaysPerYear: newLeaveDays,
				// The organisation's days stay "as organisation", so a change there applies.
				workDays: sameDays(newWorkDays, orgWorkDays) ? null : newWorkDays,
				employer: personal ? newEmployer : undefined
			});
			if (startsEmployment) {
				await setPreviousEmployer(newContractDate, previousDays ?? 0);
			}
			newContractDate = '';
			newContractNote = '';
			await refreshAll();
		} catch (err) {
			saveError = errorMessage(err, i18n.t('settings.worktime.saveFailed'));
		} finally {
			addingContract = false;
		}
	}

	async function removeContract(id: string) {
		busyId = id;
		saveError = '';
		try {
			await deleteContract(id);
			await refreshAll();
		} catch (err) {
			saveError = errorMessage(err, i18n.t('settings.worktime.saveFailed'));
		} finally {
			busyId = null;
		}
	}
</script>

<p class="hint">{i18n.t('contracts.help')}{hintSuffix}</p>
{#if readOnly}
	<p class="hint read-only">{i18n.t('contracts.readOnly')}</p>
{/if}

{#if contracts.length === 0}
	<p class="empty">{i18n.t('contracts.empty')}</p>
{:else}
	<table class="contract-table table">
		<thead>
			<tr>
				<th>{i18n.t('contracts.col.validFrom')}</th>
				<th class="num">{i18n.t('contracts.col.hours')}</th>
				<th class="num">{i18n.t('contracts.col.leaveDays')}</th>
				<th>{i18n.t('contracts.col.workDays')}</th>
				{#if personal}<th>{i18n.t('contracts.col.employer')}</th>{/if}
				<th>{i18n.t('contracts.col.note')}</th>
				{#if !readOnly}<th></th>{/if}
			</tr>
		</thead>
		<tbody>
			{#each contracts as c (c.id)}
				<tr class={{ 'contract-table__active': c.id === active?.id }}>
					<td>
						{fmtDate(c.validFrom)}
						{#if c.id === active?.id}
							<span class="contract-badge">{i18n.t('contracts.current')}</span>
						{/if}
					</td>
					<td class="num">
						{#if c.weeklyHoursTarget === 0}
							<span class="exit">{i18n.t('contracts.exit')}</span>
						{:else}
							{c.weeklyHoursTarget}
						{/if}
					</td>
					<td class="num">
						{c.weeklyHoursTarget === 0 || c.leaveDaysPerYear === null
							? '—'
							: formatDays(c.leaveDaysPerYear, i18n.locale)}
					</td>
					<td class="note">
						{c.workDays ? formatWorkDays(c.workDays, i18n.locale) : i18n.t('contracts.workDaysOrg')}
					</td>
					{#if personal}<td>{c.employer || '—'}</td>{/if}
					<td class="note">{c.note || '—'}</td>
					{#if !readOnly}<td class="actions">
							<button
								type="button"
								class="delete-btn"
								title={i18n.t('common.delete')}
								disabled={busyId === c.id}
								onclick={() => removeContract(c.id)}
							>
								<svg
									width="14"
									height="14"
									viewBox="0 0 24 24"
									fill="none"
									stroke="currentColor"
									stroke-width="2"
								>
									<polyline points="3 6 5 6 21 6" />
									<path d="M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6" />
									<path d="M10 11v6" />
									<path d="M14 11v6" />
									<path d="M9 6V4h6v2" />
								</svg>
							</button>
						</td>{/if}
				</tr>
			{/each}
		</tbody>
	</table>
{/if}

{#if !readOnly}<div class="add-form">
		<p class="add-form__title">{i18n.t('contracts.newEntry')}</p>
		<div class="add-form__grid">
			<div class="field">
				<Label for="contract-date">{i18n.t('contracts.validFromRequired')}</Label>
				<DateInput id="contract-date" bind:value={newContractDate} required />
			</div>
			<div class="field">
				<Label for="contract-hours">{i18n.t('contracts.col.hours')}</Label>
				<Input
					id="contract-hours"
					type="number"
					min="0"
					max="168"
					step="0.5"
					bind:value={newContractHours}
					class="font-mono"
				/>
			</div>
			<div class="field">
				<Label for="contract-note">{i18n.t('contracts.col.note')}</Label>
				<Input
					id="contract-note"
					type="text"
					bind:value={newContractNote}
					placeholder={i18n.t('contracts.notePlaceholder')}
				/>
			</div>
		</div>
		{#if newContractHours > 0}
			<ContractLeaveFields
				bind:leaveDays={newLeaveDays}
				bind:workDays={newWorkDays}
				bind:employer={newEmployer}
				{personal}
				idPrefix="contract-new"
			/>
		{/if}
		{#if startsEmployment}
			<PreviousEmployerField
				validFrom={newContractDate}
				onchange={(v) => (previousDays = v)}
				idPrefix="contract-new"
			/>
		{/if}
		{#if saveError}
			<p class="save-error" role="alert">{saveError}</p>
		{/if}
		<div class="add-form__actions">
			<Button
				type="button"
				variant="default"
				onclick={saveNewContract}
				disabled={addingContract || !newContractDate}
			>
				{addingContract ? i18n.t('contracts.adding') : i18n.t('contracts.add')}
			</Button>
		</div>
	</div>{/if}

<style>
	.hint {
		font-size: 12px;
		color: var(--slate);
		margin: 0 0 16px;
		line-height: 1.5;
	}

	.read-only {
		color: var(--ink);
	}

	.save-error {
		color: var(--danger);
		font-size: 12px;
		margin: 8px 0 0;
	}

	.empty {
		color: var(--slate);
		font-size: 13px;
		margin: 0 0 16px;
	}

	.contract-table {
		margin-bottom: 16px;
	}

	.contract-table__active td {
		background: var(--bg-sub, rgba(0, 0, 0, 0.02));
	}

	.num {
		text-align: right;
		font-family: var(--font-mono);
	}

	.note {
		color: var(--slate);
	}

	.actions {
		text-align: right;
		width: 40px;
	}

	.contract-badge {
		margin-left: 6px;
		font-size: 10px;
		font-weight: 600;
		color: var(--ink);
	}

	.exit {
		color: var(--danger);
	}

	.delete-btn {
		background: none;
		border: none;
		cursor: pointer;
		color: var(--danger);
		padding: 2px 4px;
	}

	.delete-btn:disabled {
		opacity: 0.5;
		cursor: not-allowed;
	}

	.add-form {
		border-top: 1px solid var(--line);
		padding-top: 16px;
	}

	.add-form__title {
		font-size: 12px;
		font-weight: 600;
		color: var(--ink);
		margin: 0 0 10px;
	}

	.add-form__grid {
		display: grid;
		grid-template-columns: 1fr 100px 1fr;
		gap: 10px;
		align-items: end;
	}

	.add-form__actions {
		margin-top: 10px;
		display: flex;
		justify-content: flex-end;
	}

	.field {
		margin: 0;
	}

	@media (max-width: 640px) {
		.add-form__grid {
			grid-template-columns: 1fr;
		}
	}
</style>
