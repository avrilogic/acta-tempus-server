<script lang="ts">
	import { refreshAll } from '#lib/refresh.svelte.js';
	import * as Select from '#lib/components/ui/select/index.js';
	import { errorMessage } from '#lib/api.js';
	import { subscribeRegion, type HolidayRegions } from '#lib/calls/holidays.js';
	import { i18n } from '#lib/i18n/index.js';
	import { formatDayKey } from '#lib/leave/format.js';
	import type { HolidayRegion, ImportedHoliday } from '#lib/types.js';

	/**
	 * Public holidays by region: pick the regions whose holidays apply, see
	 * what they import per year. The team's work-time settings and a personal
	 * organisation's profile use the same panel (`holidays:manage`).
	 */
	let { allRegions, subscribedRegionIds, importedHolidays }: HolidayRegions = $props();

	let busy = $state<Record<string, boolean>>({});
	let failure = $state('');

	async function toggle(regionId: string, subscribed: boolean) {
		busy = { ...busy, [regionId]: true };
		try {
			await subscribeRegion(regionId, !subscribed);
			failure = '';
			await refreshAll();
		} catch (err) {
			failure = errorMessage(err, i18n.t('settings.worktime.saveFailed'));
		} finally {
			busy = { ...busy, [regionId]: false };
		}
	}

	const grouped = $derived(
		allRegions.reduce((acc: Record<string, HolidayRegion[]>, r) => {
			const key = `${r.countryCode}||${r.countryName}`;
			(acc[key] ??= []).push(r);
			return acc;
		}, {})
	);

	const sortRegions = (list: HolidayRegion[]) =>
		[...list].sort((a, b) => {
			if (!a.subdivisionCode) return -1;
			if (!b.subdivisionCode) return 1;
			return (a.subdivisionName ?? '').localeCompare(b.subdivisionName ?? '');
		});

	// One holiday per date: several subscribed regions often share it.
	const unique = $derived.by(() => {
		const byDate = new Map<string, ImportedHoliday>();
		for (const h of importedHolidays) if (!byDate.has(h.date)) byDate.set(h.date, h);
		return [...byDate.values()].sort((a, b) => a.date.localeCompare(b.date));
	});

	const thisYear = new Date().getFullYear();
	const years = $derived([...new Set(unique.map((h) => Number(h.date.slice(0, 4))))].sort());
	let picked = $state<string | null>(null);
	// This year, else the next year with holidays, else the last one.
	const selectedYear = $derived(
		picked ??
			String(
				years.includes(thisYear)
					? thisYear
					: (years.find((y) => y > thisYear) ?? years[years.length - 1] ?? thisYear)
			)
	);
	const shown = $derived(unique.filter((h) => h.date.startsWith(selectedYear)));

	function regionName(regionId: string) {
		const r = allRegions.find((x) => x.id === regionId);
		if (!r) return regionId;
		return r.subdivisionCode
			? `${r.countryCode} – ${r.subdivisionName}`
			: `${r.countryName} (${i18n.t('holidays.national')})`;
	}
</script>

<div class="card" data-testid="holiday-regions">
	<div class="card__hd">
		<div>
			<h3 class="card__title">{i18n.t('settings.worktime.regionsTitle')}</h3>
			<p class="card__sub">{i18n.t('settings.worktime.regionsSub')}</p>
		</div>
	</div>

	{#if allRegions.length === 0}
		<p class="empty">{i18n.t('settings.worktime.regionsEmpty')}</p>
	{:else}
		{#if failure}
			<div class="alert alert--danger" style="margin-bottom:12px">{failure}</div>
		{/if}
		<div class="countries">
			{#each Object.entries(grouped) as [key, regions] (key)}
				{const [countryCode, countryName] = $derived(key.split('||'))}
				<div>
					<div class="country">{countryName} ({countryCode})</div>
					<div class="regions">
						{#each sortRegions(regions) as region (region.id)}
							{const on = $derived(subscribedRegionIds.includes(region.id))}
							<button
								type="button"
								class={['region', { 'region--on': on }]}
								aria-pressed={on}
								data-testid="holiday-region"
								data-region={region.id}
								disabled={busy[region.id]}
								onclick={() => toggle(region.id, on)}
							>
								{region.subdivisionCode
									? (region.subdivisionName ?? region.subdivisionCode)
									: i18n.t('holidays.national')}
								{#if !region.subdivisionCode}
									<span class="region__all">({i18n.t('holidays.whole')})</span>
								{/if}
							</button>
						{/each}
					</div>
				</div>
			{/each}
		</div>
	{/if}
</div>

{#if subscribedRegionIds.length > 0}
	<div class="card" data-testid="imported-holidays">
		<div class="card__hd">
			<div>
				<h3 class="card__title">{i18n.t('settings.worktime.importedTitle')}</h3>
				<p class="card__sub">{i18n.t('holidays.importedCount', { count: unique.length })}</p>
			</div>
			{#if years.length > 1}
				<Select.Root
					type="single"
					value={selectedYear}
					onValueChange={(v) => (picked = v)}
					items={years.map((y) => ({ value: String(y), label: String(y) }))}
				>
					<Select.Trigger size="sm" class="w-[88px]">{selectedYear}</Select.Trigger>
					<Select.Content>
						{#each years as y (y)}
							<Select.Item value={String(y)} label={String(y)} />
						{/each}
					</Select.Content>
				</Select.Root>
			{/if}
		</div>

		{#if shown.length === 0}
			<p class="empty">{i18n.t('holidays.noneInYear', { year: selectedYear })}</p>
		{:else}
			<ul class="list">
				{#each shown as h (h.id)}
					<li class={{ overridden: h.isOverridden }} data-testid="imported-holiday">
						<span class="list__date">{formatDayKey(h.date, i18n.locale)}</span>
						<span class="list__name">{h.name}</span>
						<span class="list__region">{regionName(h.regionId)}</span>
						{#if h.isOverridden}
							<span class="badge badge--grey" style="font-size:10px">
								{i18n.t('holidays.overridden')}
							</span>
						{/if}
					</li>
				{/each}
			</ul>
		{/if}
	</div>
{/if}

<style>
	.empty {
		padding: 16px 0;
		margin: 0;
		color: var(--mute);
		font-size: 13px;
	}

	.countries {
		display: flex;
		flex-direction: column;
		gap: 16px;
		margin-top: 8px;
	}

	.country {
		font-size: 12px;
		font-weight: 700;
		color: var(--slate);
		text-transform: uppercase;
		letter-spacing: 0.05em;
		margin-bottom: 6px;
	}

	.regions {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
	}

	.region {
		display: flex;
		align-items: center;
		gap: 5px;
		padding: 4px 10px;
		border-radius: var(--r-2);
		border: 1px solid var(--line);
		background: transparent;
		color: var(--ink);
		font-size: 12px;
		cursor: pointer;
		transition: all 100ms;
	}

	.region:disabled {
		opacity: 0.6;
	}

	.region--on {
		border-color: var(--wine);
		background: var(--wine);
		color: #fff;
	}

	.region__all {
		font-size: 10px;
		opacity: 0.7;
	}

	.list {
		list-style: none;
		margin: 8px 0 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 2px;
	}

	.list li {
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 7px 0;
		border-bottom: 1px solid var(--line);
	}

	.list li.overridden {
		opacity: 0.5;
	}

	.list__date {
		font-family: var(--font-mono);
		font-size: 12px;
		color: var(--slate);
		min-width: 120px;
	}

	.list__name {
		font-size: 13px;
		font-weight: 600;
		color: var(--ink);
		flex: 1;
	}

	.list__region {
		font-size: 11px;
		color: var(--slate);
	}
</style>
