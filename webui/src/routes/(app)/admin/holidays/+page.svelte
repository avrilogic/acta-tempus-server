<script lang="ts">
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { errorMessage, errorText } from '#lib/api.js';
	import {
		importRegions,
		previewHolidays,
		syncHolidays,
		updateSyncConfig,
		type ImportResult
	} from '#lib/calls/holidays.js';
	import { resolve } from '$app/paths';
	import { untrack } from 'svelte';
	import { refreshAll } from '#lib/refresh.svelte.js';
	import AppDialog from '#lib/components/AppDialog.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import * as Select from '#lib/components/ui/select/index.js';
	import { i18n } from '#lib/i18n/index.js';
	import type { HolidayRegion, ImportedHoliday } from '#lib/types.js';

	let { data } = $props();

	const regions = $derived(data.regions);
	const syncConfig = $derived(data.syncConfig);
	const syncedCount = $derived(regions.filter((r) => r.lastSyncedAt).length);

	interface Country {
		code: string;
		name: string;
		/** The country itself, then its parts by name. */
		regions: HolidayRegion[];
	}

	const countries = $derived.by(() => {
		const byCode = new Map<string, Country>();
		for (const r of regions) {
			const country = byCode.get(r.countryCode);
			if (country) country.regions.push(r);
			else byCode.set(r.countryCode, { code: r.countryCode, name: r.countryName, regions: [r] });
		}
		const part = (r: HolidayRegion) => (r.subdivisionCode ? (r.subdivisionName ?? '') : '');
		const list = [...byCode.values()].sort((a, b) => a.name.localeCompare(b.name, i18n.locale));
		for (const c of list) {
			c.regions.sort(
				(a, b) =>
					Number(!!a.subdivisionCode) - Number(!!b.subdivisionCode) ||
					part(a).localeCompare(part(b), i18n.locale)
			);
		}
		return list;
	});

	const currentYear = new Date().getFullYear();
	const years = Array.from({ length: 6 }, (_, i) => currentYear - 1 + i);
	const PRIORITY_COUNTRIES = ['DE', 'AT', 'CH'];

	const dateLocale = $derived(i18n.locale === 'en' ? 'en-US' : 'de-DE');

	const regionLabel = (r: HolidayRegion) =>
		r.subdivisionName ?? i18n.t('admin.holidays.nationalParen', { country: r.countryName });
	/** Below the name of its country. */
	const partLabel = (r: HolidayRegion) =>
		r.subdivisionCode
			? (r.subdivisionName ?? r.subdivisionCode)
			: i18n.t('admin.holidays.national');

	// ── Preview dialog ───────────────────────────────────────────────────────
	let previewOpen = $state(false);
	let previewRegionId = $state('');
	let previewCountry = $state('DE');
	let previewYear = $state(String(currentYear));
	let previewed = $state.raw<ImportedHoliday[]>([]);
	let previewLoading = $state(false);
	let previewError = $state('');

	const previewRegion = $derived(regions.find((r) => r.id === previewRegionId) ?? null);
	const previewRegions = $derived(countries.find((c) => c.code === previewCountry)?.regions ?? []);

	const yearItems = years.map((y) => ({ value: String(y), label: String(y) }));
	const countryItems = $derived.by(() => {
		const rank = (code: string) => {
			const i = PRIORITY_COUNTRIES.indexOf(code);
			return i < 0 ? PRIORITY_COUNTRIES.length : i;
		};
		return countries
			.toSorted((a, b) => rank(a.code) - rank(b.code))
			.map((c) => ({ value: c.code, label: c.name }));
	});
	const regionItems = $derived(previewRegions.map((r) => ({ value: r.id, label: regionLabel(r) })));

	async function loadPreview() {
		if (!previewRegionId) return;
		previewLoading = true;
		previewError = '';
		try {
			previewed = await previewHolidays(previewRegionId, Number(previewYear));
		} catch (err) {
			previewError = errorMessage(err, i18n.t('admin.holidays.loadFailed'));
			previewed = [];
		} finally {
			previewLoading = false;
		}
	}

	function openPreview(region: HolidayRegion) {
		previewRegionId = region.id;
		previewCountry = region.countryCode;
		previewYear = String(currentYear);
		previewOpen = true;
		showAllRegions = false;
		loadPreview();
	}

	function onPreviewCountryChange() {
		previewRegionId = previewRegions[0]?.id ?? '';
		loadPreview();
	}

	// ── Cron config ────────────────────────────────────────────────────────
	let cronSchedule = $state(untrack(() => data.syncConfig.cronSchedule));
	let isActive = $state(untrack(() => data.syncConfig.isActive));
	let yearsAhead = $state(untrack(() => data.syncConfig.yearsAhead));
	let configBusy = $state(false);
	let configSaved = $state(false);
	let configError = $state('');

	async function saveConfig() {
		configBusy = true;
		configError = '';
		try {
			await updateSyncConfig({ cronSchedule, isActive, yearsAhead });
			configSaved = true;
			await refreshAll();
			setTimeout(() => (configSaved = false), 2000);
		} catch (err) {
			configError = errorMessage(err, i18n.t('admin.holidays.error'));
		} finally {
			configBusy = false;
		}
	}

	// ── Imports by hand ────────────────────────────────────────────────────
	/** A call that did not get through reads like an import that failed. */
	async function imported(action: () => Promise<ImportResult>): Promise<ImportResult> {
		try {
			const result = await action();
			await refreshAll();
			return result;
		} catch (err) {
			return { success: false, message: errorText(err) };
		}
	}

	let syncBusy = $state(false);
	let syncResult = $state<ImportResult | null>(null);

	async function triggerSync() {
		syncBusy = true;
		syncResult = null;
		syncResult = await imported(syncHolidays);
		if (previewOpen) await loadPreview();
		syncBusy = false;
	}

	let regionsBusy = $state(false);
	let regionsResult = $state<ImportResult | null>(null);

	async function triggerRegions() {
		regionsBusy = true;
		regionsResult = null;
		regionsResult = await imported(importRegions);
		regionsBusy = false;
	}

	// ── Regions browser (collapsed) ─────────────────────────────────────────
	let regionSearch = $state('');
	let showAllRegions = $state(false);

	const foundCountries = $derived.by(() => {
		const q = regionSearch.trim().toLowerCase();
		const hit = (text: string | null) => !!text?.toLowerCase().includes(q);
		return countries.filter(
			(c) =>
				hit(c.name) ||
				hit(c.code) ||
				c.regions.some((r) => hit(r.subdivisionName) || hit(r.subdivisionCode))
		);
	});

	function formatDate(ms: number | null) {
		if (!ms) return '—';
		return new Date(ms).toLocaleString(dateLocale, {
			day: '2-digit',
			month: '2-digit',
			year: 'numeric',
			hour: '2-digit',
			minute: '2-digit'
		});
	}
</script>

<div class="page">
	<div class="page__header">
		<div>
			<a href={resolve('/(app)/admin')} class="settings-back">{i18n.t('admin.holidays.back')}</a>
			<h1 class="page__title">{i18n.t('admin.holidays.title')}</h1>
			<p class="page__sub">{i18n.t('admin.holidays.subtitle')}</p>
		</div>
	</div>

	<div class="settings-layout">
		<!-- Sync Config -->
		<div class="card">
			<div class="card__hd">
				<div>
					<h3 class="card__title">{i18n.t('admin.holidays.syncTitle')}</h3>
					<p class="card__sub">{i18n.t('admin.holidays.syncSub')}</p>
				</div>
			</div>

			<div class="form-stack">
				<div class="field">
					<Label for="cron-schedule">{i18n.t('admin.holidays.cron')}</Label>
					<Input
						id="cron-schedule"
						type="text"
						bind:value={cronSchedule}
						placeholder="0 2 * * 0"
						class="font-mono"
					/>
					<p class="field-hint">
						{i18n.t('admin.holidays.cronHint', { example: '0 2 * * 0' })}
					</p>
				</div>

				<div class="field">
					<Label for="years-ahead">{i18n.t('admin.holidays.yearsAhead')}</Label>
					<Input
						id="years-ahead"
						type="number"
						min="1"
						max="5"
						step="1"
						bind:value={yearsAhead}
						class="w-24"
					/>
					<p class="field-hint">
						{i18n.t('admin.holidays.yearsAheadHint', { n: yearsAhead })}
					</p>
				</div>

				<div class="flex items-center gap-2">
					<Switch id="holiday-auto" bind:checked={isActive} />
					<Label for="holiday-auto" class="text-[13px] font-normal tracking-normal normal-case">
						{i18n.t('admin.holidays.enableAuto')}
					</Label>
				</div>

				{#if configError}
					<div class="alert alert--danger">{configError}</div>
				{/if}

				<div class="form-actions" style="border-top:none;padding-top:0;margin-top:0">
					<Button type="button" onclick={saveConfig} disabled={configBusy}>
						{configBusy ? i18n.t('common.saving') : i18n.t('common.save')}
					</Button>
					{#if configSaved}
						<span style="font-size:12px;color:var(--success);font-weight:600">
							{i18n.t('common.savedCheck')}
						</span>
					{/if}
				</div>
			</div>
		</div>

		<!-- Manual Actions -->
		<div class="card">
			<div class="card__hd">
				<div>
					<h3 class="card__title">{i18n.t('admin.holidays.manualTitle')}</h3>
					<p class="card__sub">{i18n.t('admin.holidays.manualSub')}</p>
				</div>
			</div>

			<div class="form-stack">
				{#if syncConfig.lastRunAt}
					<div
						style="padding:10px 14px;background:var(--surface,#f8f8f8);border-radius:var(--r-2);border:1px solid var(--line)"
					>
						<div style="font-size:12px;color:var(--slate);margin-bottom:4px">
							{i18n.t('admin.holidays.lastSync', { when: formatDate(syncConfig.lastRunAt) })}
						</div>
						<div style="display:flex;align-items:center;gap:8px">
							<span
								class="badge {syncConfig.lastRunStatus === 'success'
									? 'badge--green'
									: 'badge--red'}"
								style="font-size:11px"
							>
								{syncConfig.lastRunStatus === 'success'
									? i18n.t('admin.holidays.statusOk')
									: i18n.t('admin.holidays.statusFail')}
							</span>
							<span style="font-size:12px;color:var(--slate)">
								{syncConfig.lastRunMessage ?? ''}
							</span>
						</div>
					</div>
				{/if}

				<div style="display:flex;flex-direction:column;gap:12px">
					<div>
						<button onclick={triggerRegions} disabled={regionsBusy} class="btn btn--ghost">
							{regionsBusy
								? i18n.t('admin.holidays.importing')
								: i18n.t('admin.holidays.importRegions')}
						</button>
						<p style="margin-top:6px;font-size:12px;color:var(--slate)">
							{i18n.t('admin.holidays.importRegionsHint')}
						</p>
						{#if regionsResult}
							<div
								class="alert {regionsResult.success ? 'alert--success' : 'alert--danger'}"
								style="margin-top:8px"
							>
								{regionsResult.message}
							</div>
						{/if}
					</div>

					<div>
						<button
							onclick={triggerSync}
							disabled={syncBusy || regions.length === 0}
							class="btn btn--primary"
						>
							{syncBusy ? i18n.t('admin.holidays.syncing') : i18n.t('admin.holidays.syncNow')}
						</button>
						{#if regions.length === 0}
							<p style="margin-top:6px;font-size:12px;color:var(--mute)">
								{i18n.t('admin.holidays.needRegions')}
							</p>
						{:else}
							<p style="margin-top:6px;font-size:12px;color:var(--slate)">
								{i18n.t('admin.holidays.syncHint', {
									n: regions.length,
									synced: syncedCount
								})}
							</p>
						{/if}
						{#if syncResult}
							<div
								class="alert {syncResult.success ? 'alert--success' : 'alert--danger'}"
								style="margin-top:8px"
							>
								{syncResult.message}
							</div>
						{/if}
					</div>
				</div>
			</div>
		</div>

		<!-- Regions inventory (collapsed) -->
		<div class="card" style="grid-column:1/-1">
			<button
				type="button"
				class="regions-toggle"
				onclick={() => (showAllRegions = !showAllRegions)}
				aria-expanded={showAllRegions}
			>
				<span class="regions-toggle__title">
					{i18n.t('admin.holidays.regionsTitle')}
					<span class="badge badge--grey" style="font-size:10px;margin-left:6px">
						{i18n.t('admin.holidays.regionsBadge', {
							n: regions.length,
							countries: countries.length
						})}
					</span>
				</span>
				<span class="regions-toggle__chevron">{showAllRegions ? '▲' : '▼'}</span>
			</button>

			{#if showAllRegions}
				{#if regions.length === 0}
					<div style="padding:16px 0;color:var(--mute);font-size:13px">
						{i18n.t('admin.holidays.regionsEmpty')}
					</div>
				{:else}
					<div class="regions-panel">
						<p class="regions-panel__hint">
							{i18n.t('admin.holidays.regionsHint')}
						</p>
						<div class="regions-panel__search">
							<Input
								type="search"
								placeholder={i18n.t('admin.holidays.searchPlaceholder')}
								bind:value={regionSearch}
							/>
						</div>

						<div class="regions-browser">
							{#each foundCountries as country (country.code)}
								<details class="regions-country">
									<summary>
										<span>{country.name}</span>
										<span class="badge badge--grey" style="font-size:10px">
											{country.regions.length}
										</span>
									</summary>
									<div class="regions-country__list">
										{#each country.regions as region (region.id)}
											<button
												type="button"
												class="region-chip"
												title={i18n.t('admin.holidays.showImported')}
												aria-label={i18n.t('admin.holidays.showAria', { name: partLabel(region) })}
												onclick={() => openPreview(region)}
											>
												<span class="region-chip__name">{partLabel(region)}</span>
												{#if region.lastSyncedAt}
													<span
														class="region-chip__sync"
														title={i18n.t('admin.holidays.lastSyncedAt', {
															when: formatDate(region.lastSyncedAt)
														})}
													>
														✓
													</span>
												{:else}
													<span
														class="region-chip__unsynced"
														title={i18n.t('admin.holidays.notSynced')}
													>
														○
													</span>
												{/if}
												<span class="region-chip__action" aria-hidden="true">
													{i18n.t('admin.holidays.showAction')}
												</span>
											</button>
										{/each}
									</div>
								</details>
							{:else}
								<p style="font-size:13px;color:var(--mute);padding:8px 0">
									{i18n.t('admin.holidays.noSearchResults', { query: regionSearch })}
								</p>
							{/each}
						</div>
					</div>
				{/if}
			{:else}
				<p class="regions-collapsed-hint">
					{i18n.t('admin.holidays.collapsedSummary', {
						n: regions.length,
						countries: countries.length
					})}
					{#if syncedCount > 0}
						{i18n.t('admin.holidays.collapsedSynced', { synced: syncedCount })}
					{/if}
					<br />
					<span class="regions-collapsed-hint__action">
						{i18n.t('admin.holidays.collapsedAction')}
					</span>
				</p>
			{/if}
		</div>
	</div>
</div>

<AppDialog
	bind:open={previewOpen}
	title={previewRegion
		? i18n.t('admin.holidays.previewTitle', { name: regionLabel(previewRegion) })
		: ''}
	description={previewRegion
		? previewRegion.lastSyncedAt
			? i18n.t('admin.holidays.lastSyncedAt', { when: formatDate(previewRegion.lastSyncedAt) })
			: i18n.t('admin.holidays.notSynced')
		: undefined}
	maxWidth="sm:max-w-lg"
	contentClass="holiday-preview-dialog"
>
	<div class="holiday-filters">
		<div class="field" style="margin:0;flex:0 1 160px">
			<Label for="preview-country">{i18n.t('admin.holidays.country')}</Label>
			<Select.Root
				type="single"
				bind:value={previewCountry}
				items={countryItems}
				onValueChange={onPreviewCountryChange}
			>
				<Select.Trigger id="preview-country" class="w-full">
					<Select.Value placeholder={i18n.t('admin.holidays.country')} />
				</Select.Trigger>
				<Select.Content>
					{#each countryItems as item (item.value)}
						<Select.Item value={item.value} label={item.label} />
					{/each}
				</Select.Content>
			</Select.Root>
		</div>

		<div class="field" style="margin:0;flex:1;min-width:160px">
			<Label for="preview-region">{i18n.t('admin.holidays.region')}</Label>
			<Select.Root
				type="single"
				bind:value={previewRegionId}
				items={regionItems}
				onValueChange={loadPreview}
			>
				<Select.Trigger id="preview-region" class="w-full">
					<Select.Value placeholder={i18n.t('admin.holidays.region')} />
				</Select.Trigger>
				<Select.Content>
					{#each regionItems as item (item.value)}
						<Select.Item value={item.value} label={item.label} />
					{/each}
				</Select.Content>
			</Select.Root>
		</div>

		<div class="field" style="margin:0">
			<Label for="preview-year">{i18n.t('admin.holidays.year')}</Label>
			<Select.Root
				type="single"
				bind:value={previewYear}
				items={yearItems}
				onValueChange={loadPreview}
			>
				<Select.Trigger id="preview-year" class="w-24">
					<Select.Value placeholder={i18n.t('admin.holidays.year')} />
				</Select.Trigger>
				<Select.Content>
					{#each yearItems as item (item.value)}
						<Select.Item value={item.value} label={item.label} />
					{/each}
				</Select.Content>
			</Select.Root>
		</div>
	</div>

	{#if previewError}
		<div class="alert alert--danger">{previewError}</div>
	{:else if previewLoading}
		<div class="holiday-preview-empty">{i18n.t('admin.holidays.loading')}</div>
	{:else if previewed.length === 0}
		<div class="holiday-preview-empty">
			{i18n.t('admin.holidays.previewEmpty', { year: previewYear })}
		</div>
	{:else}
		<p class="holiday-preview-count">
			{i18n.t('admin.holidays.previewCount', {
				n: previewed.length,
				year: previewYear
			})}
		</p>
		<div class="holiday-table-wrap">
			<table class="holiday-table">
				<thead>
					<tr>
						<th>{i18n.t('admin.holidays.col.date')}</th>
						<th>{i18n.t('admin.holidays.col.day')}</th>
						<th>{i18n.t('admin.holidays.col.name')}</th>
					</tr>
				</thead>
				<tbody>
					{#each previewed as h (h.id)}
						{const dt = $derived(new Date(h.date + 'T00:00:00'))}
						{const weekday = $derived(dt.toLocaleDateString(dateLocale, { weekday: 'short' }))}
						{const isWeekend = $derived(dt.getDay() === 0 || dt.getDay() === 6)}
						<tr class={{ 'is-weekend': isWeekend }}>
							<td class="holiday-table__date">
								{dt.toLocaleDateString(dateLocale, {
									day: '2-digit',
									month: '2-digit',
									year: 'numeric'
								})}
							</td>
							<td class={['holiday-table__weekday', { 'is-weekend': isWeekend }]}>{weekday}</td>
							<td class="holiday-table__name">{h.name}</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	{/if}
	{#snippet footer()}
		<Button variant="outline" class="min-w-24" onclick={() => (previewOpen = false)}>
			{i18n.t('common.close')}
		</Button>
	{/snippet}
</AppDialog>

<style>
	:global(.holiday-preview-dialog) {
		max-height: min(90vh, 720px);
		overflow: hidden;
	}

	.holiday-preview-count {
		margin: 0 0 8px;
		font-size: 12px;
		color: var(--slate);
	}

	.holiday-preview-empty {
		padding: 32px 0;
		text-align: center;
		color: var(--mute);
		font-size: 13px;
	}

	.holiday-filters {
		display: flex;
		gap: 10px;
		align-items: flex-end;
		flex-wrap: wrap;
		margin-bottom: 16px;
	}

	.holiday-table-wrap {
		overflow: auto;
		max-height: min(400px, 50vh);
		border: 1px solid var(--line);
		border-radius: var(--r-2);
	}

	.holiday-table {
		width: 100%;
		border-collapse: collapse;
		font-size: 13px;
	}

	.holiday-table th {
		position: sticky;
		top: 0;
		background: var(--surface, #fafafa);
		text-align: left;
		padding: 8px 12px 8px 0;
		font-size: 11px;
		font-weight: 700;
		color: var(--slate);
		text-transform: uppercase;
		letter-spacing: 0.05em;
		border-bottom: 2px solid var(--line);
		z-index: 1;
	}

	.holiday-table th:first-child {
		padding-left: 12px;
	}

	.holiday-table td {
		padding: 7px 12px 7px 0;
		border-bottom: 1px solid var(--line);
	}

	.holiday-table td:first-child {
		padding-left: 12px;
	}

	.holiday-table tr.is-weekend {
		background: color-mix(in srgb, var(--wine) 4%, transparent);
	}

	.holiday-table__date {
		font-family: var(--font-mono);
		font-size: 12px;
		color: var(--slate);
		white-space: nowrap;
	}

	.holiday-table__weekday {
		font-size: 12px;
		color: var(--slate);
		white-space: nowrap;
	}

	.holiday-table__weekday.is-weekend {
		color: var(--wine);
	}

	.holiday-table__name {
		font-weight: 600;
		color: var(--ink);
	}

	.regions-toggle {
		display: flex;
		align-items: center;
		justify-content: space-between;
		width: 100%;
		padding: 0;
		border: none;
		background: none;
		cursor: pointer;
		text-align: left;
		font: inherit;
		color: inherit;
	}

	.regions-toggle__title {
		display: flex;
		align-items: center;
		font-size: 15px;
		font-weight: 700;
		color: var(--ink);
	}

	.regions-toggle__chevron {
		font-size: 11px;
		color: var(--slate);
	}

	.regions-collapsed-hint {
		font-size: 12px;
		color: var(--slate);
		margin: 0;
		padding-top: 4px;
		line-height: 1.5;
	}

	.regions-collapsed-hint__action {
		color: var(--ink);
	}

	.regions-panel {
		margin-top: var(--s-4);
		padding-top: var(--s-4);
		border-top: 1px solid var(--line);
	}

	.regions-panel__hint {
		margin: 0 0 var(--s-4);
		padding: 10px 12px;
		font-size: 12px;
		line-height: 1.5;
		color: var(--slate);
		background: color-mix(in srgb, var(--wine) 5%, var(--surface, #f8f8f8));
		border: 1px solid var(--line);
		border-radius: var(--r-2);
	}

	.regions-panel__search {
		margin-bottom: var(--s-4);
	}

	.regions-browser {
		display: block;
		max-height: min(560px, 75vh);
		overflow-y: auto;
		padding-right: 4px;
	}

	.regions-country {
		flex-shrink: 0;
		border: 1px solid var(--line);
		border-radius: var(--r-2);
		margin-bottom: 8px;
	}

	.regions-country:last-child {
		margin-bottom: 0;
	}

	.regions-country summary {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 8px;
		min-height: 44px;
		padding: 10px 14px;
		font-size: 14px;
		font-weight: 600;
		cursor: pointer;
		background: var(--surface, #fafafa);
		list-style: none;
		user-select: none;
	}

	.regions-country summary::-webkit-details-marker {
		display: none;
	}

	.regions-country[open] summary {
		border-bottom: 1px solid var(--line);
	}

	.regions-country__list {
		display: flex;
		flex-wrap: wrap;
		gap: 8px;
		padding: 12px 14px 14px;
		min-height: 48px;
	}

	.region-chip {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		min-height: 34px;
		padding: 6px 12px;
		border: 1px solid var(--line);
		border-radius: var(--r-2);
		font-size: 13px;
		line-height: 1.3;
		background: var(--surface, #fafafa);
		cursor: pointer;
		color: inherit;
		transition:
			border-color 100ms,
			background 100ms;
	}

	.region-chip:hover {
		border-color: var(--wine);
		background: color-mix(in srgb, var(--wine) 6%, transparent);
	}

	.region-chip__name {
		font-weight: 500;
	}

	.region-chip__sync {
		color: var(--success);
		font-size: 11px;
	}

	.region-chip__unsynced {
		color: var(--mute);
		font-size: 11px;
	}

	.region-chip__action {
		margin-left: 2px;
		font-size: 11px;
		font-weight: 600;
		color: var(--wine);
		white-space: nowrap;
	}
</style>
