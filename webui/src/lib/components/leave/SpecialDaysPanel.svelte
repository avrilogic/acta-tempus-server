<script lang="ts">
	// refreshAll also reloads the leave balance card (a browserQuery).
	import { refreshAll } from '#lib/refresh.svelte.js';
	import { toast } from 'svelte-sonner';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { DateRangeInput } from '#lib/components/datetime/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import * as Select from '#lib/components/ui/select/index.js';
	import { i18n } from '#lib/i18n/index.js';
	import { errorMessage } from '#lib/api.js';
	import { addSpecialDay, deleteSpecialDay } from '#lib/calls/leave.js';
	import type { SpecialDayLike } from '#lib/leave/days.js';
	import { formatDayKey, formatDayMonth } from '#lib/leave/format.js';

	/**
	 * Holidays, half working days and closures of the organisation or of one
	 * person (specs/010 US4, D7). Settings → Arbeitszeit for team organisations,
	 * the profile for a personal organisation.
	 */
	let {
		specialDays,
		members = [],
		personal = false
	}: {
		specialDays: SpecialDayLike[];
		/** Team organisations: a special day can apply to one member only. */
		members?: { id: string; name: string }[];
		personal?: boolean;
	} = $props();

	type Kind = 'holiday' | 'half' | 'closure';

	let addOpen = $state(false);
	let kind = $state<Kind>('holiday');
	let dateFrom = $state('');
	let dateTo = $state('');
	let yearly = $state(false);
	let halfClosure = $state(false);
	let note = $state('');
	let appliesTo = $state('all');
	let busy = $state(false);
	let failure = $state('');

	const kindItems = $derived.by(() => {
		void i18n.locale;
		return [
			{ value: 'holiday', label: i18n.t('specialDays.kind.holiday') },
			{ value: 'half', label: i18n.t('specialDays.kind.half') },
			{ value: 'closure', label: i18n.t('specialDays.kind.closure') }
		];
	});
	const memberItems = $derived([
		{ value: 'all', label: i18n.t('specialDays.everyone') },
		...members.map((m) => ({ value: m.id, label: m.name }))
	]);
	const labelOf = (items: { value: string; label: string }[], v: string) =>
		items.find((i) => i.value === v)?.label ?? '';

	const sorted = $derived(
		[...specialDays].sort(
			(a, b) => a.dateFrom.localeCompare(b.dateFrom) || a.id.localeCompare(b.id)
		)
	);

	function reset(
		next: Partial<{ kind: Kind; from: string; to: string; yearly: boolean; note: string }> = {}
	) {
		kind = next.kind ?? 'holiday';
		dateFrom = next.from ?? '';
		dateTo = next.to ?? '';
		yearly = next.yearly ?? false;
		halfClosure = false;
		note = next.note ?? '';
		appliesTo = 'all';
		failure = '';
		addOpen = true;
	}

	const year = new Date().getFullYear();
	const quick = $derived.by(() => {
		void i18n.locale;
		return [
			{
				label: i18n.t('specialDays.quick.eve'),
				apply: () =>
					reset({
						kind: 'half',
						from: `${year}-12-24`,
						yearly: true,
						note: i18n.t('specialDays.name.eve')
					})
			},
			{
				label: i18n.t('specialDays.quick.nye'),
				apply: () =>
					reset({
						kind: 'half',
						from: `${year}-12-31`,
						yearly: true,
						note: i18n.t('specialDays.name.nye')
					})
			},
			{
				label: i18n.t('specialDays.quick.closure'),
				apply: () =>
					reset({
						kind: 'closure',
						from: `${year}-12-27`,
						to: `${year}-12-31`,
						note: i18n.t('specialDays.kind.closure')
					})
			}
		];
	});

	async function save() {
		if (!dateFrom) return;
		busy = true;
		failure = '';
		try {
			await addSpecialDay({
				kind: kind === 'closure' ? 'closure' : 'holiday',
				halfDay: kind === 'half' || (kind === 'closure' && halfClosure),
				dateFrom,
				dateTo: yearly || !dateTo ? undefined : dateTo,
				yearly,
				note: note.trim(),
				userId: appliesTo === 'all' ? null : appliesTo
			});
			addOpen = false;
			await refreshAll();
		} catch (err) {
			failure = errorMessage(err, i18n.t('settings.worktime.saveFailed'));
		} finally {
			busy = false;
		}
	}

	async function remove(id: string) {
		try {
			await deleteSpecialDay(id);
			await refreshAll();
		} catch (err) {
			toast.error(errorMessage(err, i18n.t('settings.worktime.saveFailed')));
		}
	}

	function dateLabel(day: SpecialDayLike) {
		void i18n.locale;
		if (day.yearly) {
			return i18n.t('specialDays.yearlyOn', { date: formatDayMonth(day.dateFrom, i18n.locale) });
		}
		if (day.dateTo !== day.dateFrom) {
			return `${formatDayKey(day.dateFrom, i18n.locale)} – ${formatDayKey(day.dateTo, i18n.locale)}`;
		}
		return formatDayKey(day.dateFrom, i18n.locale);
	}

	function kindLabel(day: SpecialDayLike) {
		void i18n.locale;
		if (day.kind === 'closure') {
			return i18n.t('specialDays.kind.closure') + (day.halfDay ? ' ½' : '');
		}
		return day.halfDay ? i18n.t('specialDays.kind.half') : i18n.t('specialDays.kind.holiday');
	}

	const memberName = (id: string | null) =>
		id === null ? i18n.t('specialDays.everyone') : (members.find((m) => m.id === id)?.name ?? '—');
</script>

<div class="card" data-testid="special-days">
	<div class="card__hd">
		<div>
			<h3 class="card__title">{i18n.t('specialDays.title')}</h3>
			<p class="card__sub">
				{personal ? i18n.t('specialDays.subPersonal') : i18n.t('specialDays.sub')}
			</p>
		</div>
		<button
			type="button"
			class="btn btn--ghost btn--sm"
			onclick={() => (addOpen ? (addOpen = false) : reset())}
		>
			+ {i18n.t('specialDays.add')}
		</button>
	</div>

	<div class="quick">
		<span>{i18n.t('specialDays.quick')}</span>
		{#each quick as q (q.label)}
			<button type="button" class="chip" onclick={q.apply}>{q.label}</button>
		{/each}
	</div>

	{#if addOpen}
		<div class="form-stack add">
			<div class="grid">
				<div class="field">
					<Label for="sd-kind">{i18n.t('specialDays.kind')}</Label>
					<Select.Root type="single" bind:value={kind} items={kindItems}>
						<Select.Trigger id="sd-kind" class="w-full">{labelOf(kindItems, kind)}</Select.Trigger>
						<Select.Content>
							{#each kindItems as item (item.value)}
								<Select.Item value={item.value} label={item.label} />
							{/each}
						</Select.Content>
					</Select.Root>
				</div>
				<DateRangeInput
					inline
					bind:from={dateFrom}
					bind:to={dateTo}
					fromId="sd-from"
					toId="sd-to"
					fromLabel={i18n.t('specialDays.from')}
					toLabel={i18n.t('specialDays.to')}
					toDisabled={yearly}
					showDays={false}
				/>
				<div class="field">
					<Label for="sd-note">{i18n.t('specialDays.note')}</Label>
					<Input
						id="sd-note"
						bind:value={note}
						placeholder={i18n.t('specialDays.notePlaceholder')}
					/>
				</div>
				{#if !personal && members.length > 0}
					<div class="field">
						<Label for="sd-for">{i18n.t('specialDays.appliesTo')}</Label>
						<Select.Root type="single" bind:value={appliesTo} items={memberItems}>
							<Select.Trigger id="sd-for" class="w-full">
								{labelOf(memberItems, appliesTo)}
							</Select.Trigger>
							<Select.Content>
								{#each memberItems as item (item.value)}
									<Select.Item value={item.value} label={item.label} />
								{/each}
							</Select.Content>
						</Select.Root>
					</div>
				{/if}
			</div>
			<div class="checks">
				<label class="check">
					<Checkbox bind:checked={yearly} disabled={!!dateTo && dateTo !== dateFrom} />
					{i18n.t('specialDays.yearly')}
				</label>
				{#if kind === 'closure'}
					<label class="check">
						<Checkbox bind:checked={halfClosure} />
						{i18n.t('specialDays.halfClosure')}
					</label>
				{/if}
			</div>
			{#if kind === 'closure'}
				<p class="hint">{i18n.t('specialDays.closureHint')}</p>
			{/if}
			{#if failure}
				<p class="error" role="alert">{failure}</p>
			{/if}
			<div class="actions">
				<Button type="button" size="sm" onclick={save} disabled={busy || !dateFrom}>
					{busy ? i18n.t('settings.worktime.saving') : i18n.t('common.add')}
				</Button>
				<Button type="button" size="sm" variant="ghost" onclick={() => (addOpen = false)}>
					{i18n.t('common.cancel')}
				</Button>
			</div>
		</div>
	{/if}

	{#if sorted.length === 0}
		<div class="empty">{i18n.t('specialDays.empty')}</div>
	{:else}
		<ul class="list">
			{#each sorted as day (day.id)}
				<li>
					<span class="date">{dateLabel(day)}</span>
					<span class="name">{day.note || kindLabel(day)}</span>
					<span class={['badge badge--grey', { closure: day.kind === 'closure' }]}>
						{kindLabel(day)}
					</span>
					{#if !personal}
						<span class="who">{memberName(day.userId)}</span>
					{/if}
					<button
						type="button"
						class="remove"
						title={i18n.t('common.delete')}
						aria-label={i18n.t('common.delete')}
						onclick={() => remove(day.id)}
					>
						×
					</button>
				</li>
			{/each}
		</ul>
	{/if}
</div>

<style>
	.quick {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 6px;
		font-size: 12px;
		color: var(--slate);
		margin: 4px 0 12px;
	}

	.chip {
		border: 1px solid var(--line);
		background: transparent;
		border-radius: 999px;
		padding: 3px 10px;
		font-size: 12px;
		cursor: pointer;
		color: var(--ink);
	}

	.add {
		padding-bottom: var(--s-4, 16px);
		border-bottom: 1px solid var(--line);
	}

	.grid {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(170px, 1fr));
		gap: 10px;
	}

	.field {
		margin: 0;
	}

	.checks {
		display: flex;
		gap: 16px;
	}

	.check {
		display: flex;
		align-items: center;
		gap: 6px;
		font-size: 13px;
	}

	.hint {
		font-size: 12px;
		color: var(--slate);
		margin: 0;
	}

	.error {
		color: var(--danger);
		font-size: 12px;
		margin: 0;
	}

	.actions {
		display: flex;
		gap: 8px;
	}

	.empty {
		padding: 20px 0;
		text-align: center;
		color: var(--mute);
		font-size: 13px;
	}

	.list {
		list-style: none;
		margin: 8px 0 0;
		padding: 0;
	}

	.list li {
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 7px 0;
		border-bottom: 1px solid var(--line);
	}

	.date {
		font-family: var(--font-mono);
		font-size: 12px;
		color: var(--slate);
		min-width: 190px;
	}

	.name {
		font-size: 13px;
		font-weight: 600;
		color: var(--ink);
		flex: 1;
	}

	.badge {
		font-size: 10px;
	}

	.badge.closure {
		color: var(--wine);
	}

	.who {
		font-size: 11px;
		color: var(--slate);
		min-width: 80px;
		text-align: right;
	}

	.remove {
		background: none;
		border: none;
		cursor: pointer;
		color: var(--mute);
		font-size: 16px;
		line-height: 1;
		padding: 2px 6px;
	}

	.remove:hover {
		color: var(--danger);
	}
</style>
