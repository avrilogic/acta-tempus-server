<script lang="ts">
	import { listEntries } from '#lib/calls/entries.js';
	import {
		deleteScreenshot,
		deleteScreenshots,
		listScreenshots,
		type Screenshot
	} from '#lib/calls/files.js';
	import type { TimeEntry, Project, Customer } from '#lib/types.js';
	import { i18n } from '#lib/i18n/index.js';
	import { confirmDialog } from '#lib/confirm.svelte.js';
	import AppDialog from '#lib/components/AppDialog.svelte';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { DateRangeInput } from '#lib/components/datetime/index.js';

	let { projects, customers }: { projects: Project[]; customers: Customer[] } = $props();

	function getProject(id: string | null) {
		return id ? (projects.find((p) => p.id === id) ?? null) : null;
	}
	function getCustomer(id: string | null) {
		return id ? (customers.find((c) => c.id === id) ?? null) : null;
	}

	// ── Screenshots ───────────────────────────────────────────────────────────
	let screenshots = $state<Screenshot[]>([]);
	let screenshotsLoading = $state(false);
	let lightboxId = $state<string | null>(null);
	/** The pictures of one day. */
	let lightboxList = $state.raw<Screenshot[]>([]);
	let lightboxIdx = $state(0);
	/** The own entries around that day; `null` until they are there. */
	let lightboxEntries = $state.raw<TimeEntry[] | null>(null);

	async function loadScreenshots() {
		screenshotsLoading = true;
		try {
			screenshots = await listScreenshots();
		} finally {
			screenshotsLoading = false;
		}
	}

	$effect(() => {
		loadScreenshots();
	});

	// Group screenshots by calendar day
	const screenshotsByDay = $derived(() => {
		const map = new Map<string, Screenshot[]>();
		for (const sc of screenshots) {
			const day = new Date(sc.capturedAt).toLocaleDateString('de-DE', {
				weekday: 'long',
				day: 'numeric',
				month: 'long',
				year: 'numeric'
			});
			(map.get(day) ?? (map.set(day, []), map.get(day)!)).push(sc);
		}
		return [...map.entries()];
	});

	// Find the time entry whose window contains this screenshot's timestamp
	function findEntryForScreenshot(sc: Screenshot): TimeEntry | null {
		return (
			lightboxEntries?.find(
				(e) => e.startedAt <= sc.capturedAt && sc.capturedAt <= e.startedAt + e.durationSec * 1000
			) ?? null
		);
	}

	async function openLightbox(sc: Screenshot, group: Screenshot[]) {
		lightboxList = group;
		lightboxIdx = group.indexOf(sc);
		lightboxId = sc.id;
		lightboxEntries = null;
		const at = new Date(sc.capturedAt);
		const day = (n: number) => new Date(at.getFullYear(), at.getMonth(), at.getDate() + n);
		// From the day before: an entry may run past midnight. Without them the picture still shows.
		const found = await listEntries(day(-1), day(1)).catch(() => []);
		if (lightboxList === group) lightboxEntries = found;
	}
	function lightboxPrev() {
		if (lightboxIdx > 0) {
			lightboxIdx--;
			lightboxId = lightboxList[lightboxIdx].id;
		}
	}
	function lightboxNext() {
		if (lightboxIdx < lightboxList.length - 1) {
			lightboxIdx++;
			lightboxId = lightboxList[lightboxIdx].id;
		}
	}
	function closeLightbox() {
		lightboxId = null;
	}

	const lightboxSc = $derived(lightboxId ? lightboxList[lightboxIdx] : null);
	const lightboxEntry = $derived(lightboxSc ? findEntryForScreenshot(lightboxSc) : null);
	const lightboxProject = $derived(
		lightboxEntry
			? getProject(lightboxEntry.projectId)
			: lightboxSc?.projectId
				? getProject(lightboxSc.projectId)
				: null
	);
	const lightboxCustomer = $derived(
		lightboxProject ? getCustomer(lightboxProject.customerId) : null
	);

	function formatDuration(sec: number) {
		const h = Math.floor(sec / 3600);
		const m = Math.floor((sec % 3600) / 60);
		return h > 0 ? `${h} h ${m > 0 ? m + ' min' : ''}`.trim() : `${m} min`;
	}

	function handleLightboxKey(e: KeyboardEvent) {
		if (e.key === 'ArrowLeft') lightboxPrev();
		if (e.key === 'ArrowRight') lightboxNext();
		if (e.key === 'Escape') closeLightbox();
	}

	async function remove(id: string, e: MouseEvent) {
		e.stopPropagation();
		await deleteScreenshot(id);
		screenshots = screenshots.filter((s) => s.id !== id);
		if (lightboxId === id) closeLightbox();
	}

	let showCleanup = $state(false);
	let cleanupBusy = $state(false);

	function countOlderThan(days: number) {
		const cutoff = Date.now() - days * 86400_000;
		return screenshots.filter((s) => s.capturedAt < cutoff).length;
	}

	async function runCleanup(days?: number) {
		const label = days
			? `${countOlderThan(days)} Screenshot${countOlderThan(days) !== 1 ? 's' : ''} älter als ${days} Tage`
			: `alle ${screenshots.length} Screenshots`;
		if (!(await confirmDialog({ title: i18n.t('screenshots.confirm.deleteOlder', { label }) })))
			return;
		cleanupBusy = true;
		showCleanup = false;
		try {
			await deleteScreenshots(days ? { before: Date.now() - days * 86400_000 } : {});
			if (days) {
				const cutoff = Date.now() - days * 86400_000;
				screenshots = screenshots.filter((s) => s.capturedAt >= cutoff);
			} else {
				screenshots = [];
			}
			if (lightboxId && !screenshots.find((s) => s.id === lightboxId)) closeLightbox();
		} finally {
			cleanupBusy = false;
		}
	}

	// Custom range dialog
	let showRangeDialog = $state(false);
	let rangeFrom = $state('');
	let rangeTo = $state('');

	const rangeCount = $derived(() => {
		if (!rangeFrom && !rangeTo) return 0;
		const from = rangeFrom ? new Date(rangeFrom).getTime() : 0;
		const to = rangeTo ? new Date(rangeTo).getTime() + 86400_000 - 1 : Infinity;
		return screenshots.filter((s) => s.capturedAt >= from && s.capturedAt <= to).length;
	});

	function openRangeDialog() {
		showCleanup = false;
		rangeFrom = '';
		rangeTo = '';
		showRangeDialog = true;
	}

	async function runRangeCleanup() {
		const n = rangeCount();
		if (n === 0) return;
		if (!(await confirmDialog({ title: i18n.t('screenshots.confirm.deleteInRange', { n }) })))
			return;
		cleanupBusy = true;
		showRangeDialog = false;
		try {
			const from = rangeFrom ? new Date(rangeFrom).getTime() : 0;
			const to = rangeTo ? new Date(rangeTo).getTime() + 86400_000 - 1 : Date.now();
			await deleteScreenshots({ from: rangeFrom ? from : undefined, before: to });
			screenshots = screenshots.filter((s) => !(s.capturedAt >= from && s.capturedAt <= to));
			if (lightboxId && !screenshots.find((s) => s.id === lightboxId)) closeLightbox();
		} finally {
			cleanupBusy = false;
		}
	}

	function formatTime(ts: number) {
		return new Date(ts).toLocaleTimeString('de-DE', { hour: '2-digit', minute: '2-digit' });
	}
</script>

<svelte:window onkeydown={lightboxId ? handleLightboxKey : undefined} />

<div>
	{#if screenshotsLoading}
		<div style="text-align:center;padding:60px 0;color:var(--mute)">{i18n.t('common.loading')}</div>
	{:else if screenshots.length === 0}
		<div style="text-align:center;padding:60px 0;color:var(--mute)">
			<div style="font-size:48px;margin-bottom:14px">🖥️</div>
			<p style="font-size:15px;font-weight:600;margin-bottom:6px">
				{i18n.t('screenshots.empty.title')}
			</p>
			<p style="font-size:13px">
				{i18n.t('screenshots.empty.hint')}
			</p>
		</div>
	{:else}
		<!-- Toolbar -->
		<div style="display:flex;align-items:center;justify-content:space-between;margin-bottom:20px">
			<div style="font-size:13px;color:var(--slate)">
				{i18n.t('screenshots.count', { n: screenshots.length })}
			</div>
			<DropdownMenu.Root bind:open={showCleanup}>
				<DropdownMenu.Trigger>
					{#snippet child({ props })}
						<Button {...props} variant="ghost" size="sm" disabled={cleanupBusy}>
							{i18n.t('screenshots.cleanup')}
						</Button>
					{/snippet}
				</DropdownMenu.Trigger>
				<DropdownMenu.Content align="end" class="w-60">
					{#each [7, 30, 90] as days (days)}
						{const n = $derived(countOlderThan(days))}
						<DropdownMenu.Item disabled={n === 0} onSelect={() => runCleanup(days)}>
							<span class="flex-1">
								{i18n.t('screenshots.olderThanDays', {
									label: i18n.t('members.expiry.days', { n: days })
								})}
							</span>
							<span class="text-[var(--mute)]">{n}</span>
						</DropdownMenu.Item>
					{/each}
					<DropdownMenu.Separator />
					<DropdownMenu.Item onSelect={openRangeDialog}>
						{i18n.t('screenshots.customRange')}
					</DropdownMenu.Item>
					<DropdownMenu.Separator />
					<DropdownMenu.Item variant="destructive" onSelect={() => runCleanup()}>
						<span class="flex-1">{i18n.t('screenshots.deleteAll')}</span>
						<span>{screenshots.length}</span>
					</DropdownMenu.Item>
				</DropdownMenu.Content>
			</DropdownMenu.Root>
		</div>

		<!-- Gallery grouped by day -->
		{#each screenshotsByDay() as [day, group] (day)}
			<div style="margin-bottom:32px">
				<div
					style="font-size:12px;font-weight:700;letter-spacing:0.06em;text-transform:uppercase;color:var(--slate);margin-bottom:12px;display:flex;align-items:center;gap:10px"
				>
					{day}
					<span style="font-weight:400;text-transform:none;letter-spacing:0">
						{i18n.t('screenshots.count', { n: group.length })}
					</span>
				</div>
				<div
					style="display:grid;grid-template-columns:repeat(auto-fill,minmax(200px,1fr));gap:10px"
				>
					{#each group as sc (sc.id)}
						{const thumbProj = $derived(getProject(sc.projectId))}
						{const thumbCust = $derived(thumbProj ? getCustomer(thumbProj.customerId) : null)}
						<div
							style="position:relative;aspect-ratio:16/9;border-radius:var(--r-3);overflow:hidden;cursor:zoom-in;border:1px solid var(--line);background:var(--bg-sub)"
							onclick={() => openLightbox(sc, group)}
							role="button"
							tabindex="0"
							onkeydown={(e) => e.key === 'Enter' && openLightbox(sc, group)}
						>
							<img
								src="/api/screenshots/{sc.id}"
								alt="Screenshot {formatTime(sc.capturedAt)}"
								style="width:100%;height:100%;object-fit:cover;transition:transform 150ms"
								onmouseenter={(e) =>
									((e.currentTarget as HTMLImageElement).style.transform = 'scale(1.03)')}
								onmouseleave={(e) =>
									((e.currentTarget as HTMLImageElement).style.transform = 'scale(1)')}
							/>
							<div
								style="position:absolute;bottom:0;left:0;right:0;padding:5px 7px;background:linear-gradient(transparent,rgba(0,0,0,0.65));display:flex;align-items:center;gap:5px"
							>
								{#if thumbProj}
									<div
										class="avatar-box sm"
										style="background:{thumbCust?.color ??
											'#2B6CB0'};width:16px;height:16px;font-size:7px;flex-shrink:0"
									>
										{thumbCust?.initials ?? 'AD'}
									</div>
									<span
										style="color:#fff;font-size:10px;font-weight:700;flex:1;overflow:hidden;text-overflow:ellipsis;white-space:nowrap"
									>
										{thumbProj.title}
									</span>
								{/if}
								<span
									style="color:rgba(255,255,255,0.7);font-size:10px;font-weight:600;flex-shrink:0"
								>
									{formatTime(sc.capturedAt)}
								</span>
							</div>
							<button
								onclick={(e) => remove(sc.id, e)}
								style="position:absolute;top:5px;right:5px;width:22px;height:22px;border-radius:50%;background:rgba(0,0,0,0.5);border:none;color:#fff;display:flex;align-items:center;justify-content:center;cursor:pointer;opacity:0;transition:opacity 150ms"
								onmouseenter={(e) => ((e.currentTarget as HTMLElement).style.opacity = '1')}
								title={i18n.t('common.delete')}
							>
								<svg
									width="10"
									height="10"
									viewBox="0 0 24 24"
									fill="none"
									stroke="currentColor"
									stroke-width="2.5"
								>
									<line x1="18" y1="6" x2="6" y2="18" /><line x1="6" y1="6" x2="18" y2="18" />
								</svg>
							</button>
						</div>
					{/each}
				</div>
			</div>
		{/each}
	{/if}
</div>

<!-- Range cleanup dialog -->
<AppDialog
	bind:open={showRangeDialog}
	title={i18n.t('screenshots.range.title')}
	maxWidth="sm:max-w-sm"
>
	<p style="font-size:12px;color:var(--slate);margin:0 0 16px">
		{i18n.t('screenshots.range.warning')}
	</p>
	<DateRangeInput
		bind:from={rangeFrom}
		bind:to={rangeTo}
		fromId="range-from"
		toId="range-to"
		fromLabel={i18n.t('common.from')}
		toLabel={i18n.t('common.to')}
		showDays={false}
		class="mb-4"
	/>
	<div class="range-count">
		{#if rangeFrom || rangeTo}
			{#if rangeCount() === 0}
				<span>{i18n.t('screenshots.range.noneInRange')}</span>
			{:else}
				<span style="color:var(--ink);font-weight:600">
					{i18n.t('screenshots.range.affected', { n: rangeCount() })}
				</span>
			{/if}
		{:else}
			<span>{i18n.t('screenshots.range.pickRange')}</span>
		{/if}
	</div>
	{#snippet footer()}
		<Button variant="outline" onclick={() => (showRangeDialog = false)}>
			{i18n.t('common.cancel')}
		</Button>
		<Button variant="destructive" disabled={rangeCount() === 0} onclick={runRangeCleanup}>
			{i18n.t('screenshots.deleteCount', { n: rangeCount() })}
		</Button>
	{/snippet}
</AppDialog>

<!-- Lightbox -->
{#if lightboxId && lightboxSc}
	<div
		style="position:fixed;inset:0;z-index:200;background:rgba(0,0,0,0.88);display:flex;align-items:stretch;justify-content:center"
		role="dialog"
		tabindex="-1"
		onclick={closeLightbox}
		onkeydown={(e) => e.key === 'Escape' && closeLightbox()}
	>
		<!-- Prev arrow -->
		{#if lightboxIdx > 0}
			<button
				onclick={(e) => {
					e.stopPropagation();
					lightboxPrev();
				}}
				style="position:absolute;left:16px;top:50%;transform:translateY(-50%);width:40px;height:40px;border-radius:50%;background:rgba(255,255,255,0.1);border:none;color:#fff;cursor:pointer;display:flex;align-items:center;justify-content:center;transition:background 150ms;z-index:1"
				onmouseenter={(e) =>
					((e.currentTarget as HTMLElement).style.background = 'rgba(255,255,255,0.22)')}
				onmouseleave={(e) =>
					((e.currentTarget as HTMLElement).style.background = 'rgba(255,255,255,0.1)')}
				aria-label={i18n.t('screenshots.lightbox.prev')}
			>
				<svg
					width="18"
					height="18"
					viewBox="0 0 24 24"
					fill="none"
					stroke="currentColor"
					stroke-width="2.5"
				>
					<polyline points="15 18 9 12 15 6" />
				</svg>
			</button>
		{/if}

		<!-- Image + overlay wrapper -->
		<!-- svelte-ignore a11y_no_static_element_interactions -->
		<!-- svelte-ignore a11y_click_events_have_key_events -->
		<div
			class="lb-frame"
			style="position:relative;margin:auto;max-width:92vw;max-height:92vh;border-radius:var(--r-3);overflow:hidden;box-shadow:0 24px 80px rgba(0,0,0,0.7);display:flex"
			onclick={(e) => e.stopPropagation()}
		>
			<!-- Image -->
			<img
				src="/api/screenshots/{lightboxId}"
				alt="Screenshot"
				style="max-height:92vh;max-width:92vw;object-fit:contain;display:block;background:#000"
			/>

			<!-- Info overlay (bottom, 25% → 100% on hover) -->
			<div class="lb-overlay">
				<!-- top-right: close + download -->
				<div style="position:absolute;top:12px;right:12px;display:flex;gap:6px">
					<!-- eslint-disable svelte/no-navigation-without-resolve -- a file download, not a page -->
					<a
						href="/api/screenshots/{lightboxId}"
						download="screenshot-{lightboxSc.capturedAt}.jpg"
						onclick={(e) => e.stopPropagation()}
						style="width:28px;height:28px;border-radius:var(--r-2);background:rgba(0,0,0,0.55);border:none;color:rgba(255,255,255,0.8);display:flex;align-items:center;justify-content:center;text-decoration:none"
						title={i18n.t('common.download')}
					>
						<svg
							width="13"
							height="13"
							viewBox="0 0 24 24"
							fill="none"
							stroke="currentColor"
							stroke-width="2"
						>
							<path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" /><polyline
								points="7 10 12 15 17 10"
							/><line x1="12" y1="15" x2="12" y2="3" />
						</svg>
					</a>
					<!-- eslint-enable svelte/no-navigation-without-resolve -->
					<button
						onclick={closeLightbox}
						style="width:28px;height:28px;border-radius:var(--r-2);background:rgba(0,0,0,0.55);border:none;color:rgba(255,255,255,0.8);cursor:pointer;display:flex;align-items:center;justify-content:center"
						title={i18n.t('common.close')}
					>
						<svg
							width="12"
							height="12"
							viewBox="0 0 24 24"
							fill="none"
							stroke="currentColor"
							stroke-width="2.5"
						>
							<line x1="18" y1="6" x2="6" y2="18" /><line x1="6" y1="6" x2="18" y2="18" />
						</svg>
					</button>
				</div>

				<!-- bottom: info bar -->
				<div
					style="position:absolute;bottom:0;left:0;right:0;padding:14px 16px;background:linear-gradient(transparent,rgba(0,0,0,0.75) 35%)"
				>
					<!-- time + counter -->
					<div style="display:flex;align-items:baseline;gap:8px;margin-bottom:8px">
						<span style="font-size:15px;font-weight:700;color:#fff">
							{formatTime(lightboxSc.capturedAt)}
						</span>
						<span style="font-size:11px;color:rgba(255,255,255,0.45)">
							{new Date(lightboxSc.capturedAt).toLocaleDateString('de-DE', {
								day: 'numeric',
								month: 'long'
							})}
							· {lightboxIdx + 1}/{lightboxList.length}
						</span>
					</div>

					{#if lightboxProject}
						<div style="display:flex;align-items:center;gap:8px;margin-bottom:8px">
							<div
								class="avatar-box sm"
								style="background:{lightboxCustomer?.color ??
									'#2B6CB0'};width:22px;height:22px;font-size:9px;flex-shrink:0"
							>
								{lightboxCustomer?.initials ?? 'AD'}
							</div>
							<div>
								<span style="font-size:13px;font-weight:700;color:#fff">
									{lightboxProject.title}
								</span>
							</div>
						</div>
					{/if}

					{#if lightboxEntry}
						<div style="display:flex;align-items:center;gap:16px;flex-wrap:wrap">
							{#if lightboxEntry.description}
								<span
									style="font-size:12px;color:rgba(255,255,255,0.75);flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap"
								>
									{lightboxEntry.description}
								</span>
							{/if}
							<span
								style="font-size:11px;color:rgba(255,255,255,0.5);font-family:var(--font-mono);flex-shrink:0"
							>
								{formatTime(lightboxEntry.startedAt)} – {formatTime(
									lightboxEntry.startedAt + lightboxEntry.durationSec * 1000
								)}
								· {formatDuration(lightboxEntry.durationSec)}
							</span>
							{#if lightboxEntry.billable !== undefined}
								<span
									style="font-size:10px;font-weight:700;padding:1px 7px;border-radius:10px;background:{lightboxEntry.billable
										? 'rgba(198,160,18,0.3)'
										: 'rgba(255,255,255,0.12)'};color:{lightboxEntry.billable
										? '#f0c830'
										: 'rgba(255,255,255,0.5)'}"
								>
									{lightboxEntry.billable
										? i18n.t('entry.billable')
										: i18n.t('projects.status.internal')}
								</span>
							{/if}
						</div>
					{:else if lightboxSc.projectId}
						<div
							style="font-size:11px;color:rgba(255,255,255,0.4);display:flex;align-items:center;gap:5px"
						>
							<span
								style="width:6px;height:6px;border-radius:50%;background:#ff6464;display:inline-block;animation:pulse-red 1.2s infinite;flex-shrink:0"
							></span>
							{i18n.t('screenshots.lightbox.duringCapture')}
						</div>
					{:else if lightboxEntries}
						<div style="font-size:11px;color:rgba(255,255,255,0.3)">
							{i18n.t('screenshots.lightbox.noEntry')}
						</div>
					{/if}
				</div>
			</div>
		</div>

		<!-- Next arrow -->
		{#if lightboxIdx < lightboxList.length - 1}
			<button
				onclick={(e) => {
					e.stopPropagation();
					lightboxNext();
				}}
				style="position:absolute;right:16px;top:50%;transform:translateY(-50%);width:40px;height:40px;border-radius:50%;background:rgba(255,255,255,0.1);border:none;color:#fff;cursor:pointer;display:flex;align-items:center;justify-content:center;transition:background 150ms;z-index:1"
				onmouseenter={(e) =>
					((e.currentTarget as HTMLElement).style.background = 'rgba(255,255,255,0.22)')}
				onmouseleave={(e) =>
					((e.currentTarget as HTMLElement).style.background = 'rgba(255,255,255,0.1)')}
				aria-label={i18n.t('screenshots.lightbox.next')}
			>
				<svg
					width="18"
					height="18"
					viewBox="0 0 24 24"
					fill="none"
					stroke="currentColor"
					stroke-width="2.5"
				>
					<polyline points="9 18 15 12 9 6" />
				</svg>
			</button>
		{/if}
	</div>
{/if}

<style>
	.range-count {
		height: 36px;
		display: flex;
		align-items: center;
		background: var(--bg-sub);
		border-radius: var(--r-2);
		padding: 0 12px;
		font-size: 12px;
		color: var(--slate);
	}
	.lb-overlay {
		position: absolute;
		inset: 0;
		opacity: 0.25;
		transition: opacity 200ms ease;
		pointer-events: none;
	}
	.lb-overlay > * {
		pointer-events: auto;
	}
	.lb-frame:hover .lb-overlay {
		opacity: 1;
	}
</style>
