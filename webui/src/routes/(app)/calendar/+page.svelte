<script lang="ts">
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { replaceState } from '$app/navigation';
	import { resolve } from '$app/paths';
	import CalendarWeek from '#lib/components/calendar/CalendarWeek.svelte';
	import CalendarMonth from '#lib/components/calendar/CalendarMonth.svelte';
	import CalendarYear from '#lib/components/calendar/CalendarYear.svelte';
	import CalendarTeam from '#lib/components/calendar/CalendarTeam.svelte';
	import { isSolo } from '#lib/permissions.js';
	import { recordLeave } from '#lib/leave-actions.js';
	import { clampZoom, stepZoom } from '#lib/calendar-layout.js';
	import { getISOWeek, getMonday, localDateKey } from '#lib/utils.js';
	import { i18n } from '#lib/i18n/index.js';

	/**
	 * Calendar (specs/009): a week of the user's entries on a time axis, where
	 * they are moved and edited, and the month of attendance with the booked
	 * hours per day; the year of leave (specs/010). View and date live in the
	 * address (?view=week&date=…).
	 */
	let { data } = $props();

	type View = 'week' | 'month' | 'year' | 'team';
	// The team view exists in team organisations only (specs/010 US5).
	const solo = $derived(data.currentUser ? isSolo(data.currentUser) : true);
	const VIEWS = $derived<View[]>(
		solo ? ['week', 'month', 'year'] : ['week', 'month', 'year', 'team']
	);

	function parseDate(value: string | null): Date | null {
		const m = value?.match(/^(\d{4})-(\d{2})-(\d{2})$/);
		return m ? new Date(Number(m[1]), Number(m[2]) - 1, Number(m[3])) : null;
	}

	const initial = page.url.searchParams;
	const ALL_VIEWS: View[] = ['week', 'month', 'year', 'team'];
	let view = $state<View>(
		ALL_VIEWS.includes(initial.get('view') as View) ? (initial.get('view') as View) : 'week'
	);
	/** A day inside the shown week or month. */
	let anchor = $state<Date>(parseDate(initial.get('date')) ?? new Date());

	function show(nextView: View, nextAnchor: Date) {
		view = nextView;
		anchor = nextAnchor;
		const params = new URLSearchParams({ view: nextView, date: localDateKey(nextAnchor) });
		try {
			// eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved path plus its query
			replaceState(`${resolve('/(app)/calendar')}?${params}`, page.state);
		} catch {
			// before the router is ready: the address catches up on the next change
		}
	}

	/** Zoom of the week's time axis, kept per browser. */
	const ZOOM_KEY = 'acta.calendar.zoom';
	let weekZoom = $state(1);
	let zoomLoaded = false;
	onMount(() => {
		const saved = Number(localStorage.getItem(ZOOM_KEY));
		if (saved) weekZoom = clampZoom(saved);
		zoomLoaded = true;
	});
	$effect(() => {
		const z = weekZoom;
		if (!zoomLoaded) return;
		try {
			localStorage.setItem(ZOOM_KEY, String(z));
		} catch {
			// private mode: the zoom lasts for this page only
		}
	});

	const weekStart = $derived(getMonday(anchor));
	const weekEnd = $derived(
		new Date(weekStart.getFullYear(), weekStart.getMonth(), weekStart.getDate() + 7)
	);
	const year = $derived(anchor.getFullYear());
	const month = $derived(anchor.getMonth() + 1);

	function prev() {
		if (view === 'year') {
			show('year', new Date(anchor.getFullYear() - 1, 0, 1));
		} else if (view === 'week') {
			show('week', new Date(anchor.getFullYear(), anchor.getMonth(), anchor.getDate() - 7));
		} else {
			show(view, new Date(anchor.getFullYear(), anchor.getMonth() - 1, 1));
		}
	}
	function next() {
		if (view === 'year') {
			show('year', new Date(anchor.getFullYear() + 1, 0, 1));
		} else if (view === 'week') {
			show('week', new Date(anchor.getFullYear(), anchor.getMonth(), anchor.getDate() + 7));
		} else {
			show(view, new Date(anchor.getFullYear(), anchor.getMonth() + 1, 1));
		}
	}

	const label = $derived.by(() => {
		void i18n.locale;
		const tag = i18n.locale === 'en' ? 'en-US' : 'de-DE';
		if (view === 'year') return String(year);
		if (view === 'month' || view === 'team') {
			return new Date(year, month - 1, 1).toLocaleDateString(tag, {
				month: 'long',
				year: 'numeric'
			});
		}
		const last = new Date(weekEnd.getTime() - 1);
		const from = weekStart.toLocaleDateString(tag, { day: 'numeric', month: 'short' });
		const to = last.toLocaleDateString(tag, { day: 'numeric', month: 'short', year: 'numeric' });
		return `${i18n.t('calendar.week', { n: getISOWeek(weekStart) })} · ${from} – ${to}`;
	});
</script>

<div class="page kalender-page">
	<div class="page__header">
		<div>
			<h1 class="page__title">{i18n.t('calendar.title')}</h1>
			<p class="page__sub">
				{view === 'week'
					? i18n.t('calendar.subtitleWeek')
					: view === 'year'
						? i18n.t('calendar.subtitleYear')
						: view === 'team'
							? i18n.t('calendar.subtitleTeam')
							: i18n.t('calendar.subtitle')}
			</p>
		</div>
		<div class="kalender-nav">
			<div class="kalender-views" role="tablist" aria-label={i18n.t('calendar.title')}>
				{#each VIEWS as v (v)}
					<button
						type="button"
						role="tab"
						aria-selected={view === v}
						class={['kalender-views__btn', { 'kalender-views__btn--active': view === v }]}
						data-testid="calendar-view-{v}"
						onclick={() => show(v, anchor)}
					>
						{i18n.t(`calendar.view.${v}`)}
					</button>
				{/each}
			</div>
			<button
				type="button"
				class="btn btn--ghost btn--sm"
				onclick={prev}
				data-testid="calendar-prev"
				aria-label={view === 'week'
					? i18n.t('calendar.prevWeek')
					: view === 'year'
						? i18n.t('calendar.prevYear')
						: i18n.t('calendar.prevMonth')}
			>
				<svg
					width="14"
					height="14"
					viewBox="0 0 24 24"
					fill="none"
					stroke="currentColor"
					stroke-width="2.5"
					aria-hidden="true"
				>
					<polyline points="15 18 9 12 15 6" />
				</svg>
			</button>
			<span class="kalender-nav__label" data-testid="calendar-label">{label}</span>
			<button
				type="button"
				class="btn btn--ghost btn--sm"
				onclick={next}
				data-testid="calendar-next"
				aria-label={view === 'week'
					? i18n.t('calendar.nextWeek')
					: view === 'year'
						? i18n.t('calendar.nextYear')
						: i18n.t('calendar.nextMonth')}
			>
				<svg
					width="14"
					height="14"
					viewBox="0 0 24 24"
					fill="none"
					stroke="currentColor"
					stroke-width="2.5"
					aria-hidden="true"
				>
					<polyline points="9 18 15 12 9 6" />
				</svg>
			</button>
			{#if view === 'week'}
				<div class="kalender-zoom" role="group" title={i18n.t('calendar.zoom.hint')}>
					<button
						type="button"
						class="btn btn--ghost btn--sm"
						data-testid="calendar-zoom-out"
						aria-label={i18n.t('calendar.zoom.out')}
						title={i18n.t('calendar.zoom.out')}
						disabled={stepZoom(weekZoom, -1) === clampZoom(weekZoom)}
						onclick={() => (weekZoom = stepZoom(weekZoom, -1))}
					>
						−
					</button>
					<button
						type="button"
						class="btn btn--ghost btn--sm kalender-zoom__value"
						data-testid="calendar-zoom-reset"
						title={i18n.t('calendar.zoom.reset')}
						onclick={() => (weekZoom = 1)}
					>
						{Math.round(clampZoom(weekZoom) * 100)} %
					</button>
					<button
						type="button"
						class="btn btn--ghost btn--sm"
						data-testid="calendar-zoom-in"
						aria-label={i18n.t('calendar.zoom.in')}
						title={i18n.t('calendar.zoom.in')}
						disabled={stepZoom(weekZoom, 1) === clampZoom(weekZoom)}
						onclick={() => (weekZoom = stepZoom(weekZoom, 1))}
					>
						+
					</button>
				</div>
			{/if}
			<button
				type="button"
				class="btn btn--ghost btn--sm"
				onclick={() => show(view, new Date())}
				data-testid="calendar-today"
			>
				{i18n.t('calendar.today')}
			</button>
			<button
				type="button"
				class="btn btn--primary btn--sm"
				data-testid="calendar-record-leave"
				onclick={() =>
					recordLeave(localDateKey(view === 'year' || view === 'month' ? new Date() : anchor))}
			>
				{i18n.t('leave.selection.record')}
			</button>
		</div>
	</div>

	{#if view === 'week'}
		<CalendarWeek
			{weekStart}
			projects={data.projects}
			customers={data.customers}
			activities={data.activities}
			bind:zoom={weekZoom}
		/>
	{:else if view === 'month'}
		<CalendarMonth {year} {month} onShowWeek={(day) => show('week', day)} />
	{:else if view === 'team' && !solo}
		<CalendarTeam {year} {month} />
	{:else}
		<CalendarYear {year} onShowMonth={(m) => show('month', m)} />
	{/if}
</div>

<style>
	.kalender-nav {
		display: flex;
		align-items: center;
		gap: 6px;
		flex-wrap: wrap;
	}

	.kalender-nav__label {
		font-size: 15px;
		font-weight: 700;
		color: var(--ink);
		min-width: 160px;
		text-align: center;
	}

	.kalender-views {
		display: inline-flex;
		border: 1px solid var(--line);
		border-radius: var(--r-3);
		overflow: hidden;
		background: var(--white);
		margin-right: 6px;
	}

	.kalender-views__btn {
		height: 30px;
		padding: 0 14px;
		font-size: 12px;
		font-weight: 600;
		border: none;
		background: transparent;
		color: var(--slate);
		cursor: pointer;
		transition: all 120ms;
	}

	.kalender-zoom {
		display: inline-flex;
		align-items: center;
		border: 1px solid var(--line);
		border-radius: var(--r-3);
		background: var(--white);
	}

	.kalender-zoom__value {
		min-width: 52px;
		font-family: var(--font-mono);
		font-size: 11px;
	}

	.kalender-views__btn--active {
		background: var(--wine);
		color: var(--white);
	}
</style>
