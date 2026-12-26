<script lang="ts">
	import AgentMarker from '#lib/components/agent/AgentMarker.svelte';
	import { getContext, onMount, tick } from 'svelte';
	import { mergeProps } from 'bits-ui';
	import * as ContextMenu from '#lib/components/ui/context-menu/index.js';
	import * as HoverCard from '#lib/components/ui/hover-card/index.js';
	import EntryContextMenu from '#lib/components/entries/EntryContextMenu.svelte';
	import LeaveDayItems from './LeaveDayItems.svelte';
	import { revertAgentDay } from '#lib/agent-actions.js';
	import { errorText } from '#lib/api.js';
	import { listEntries } from '#lib/calls/entries.js';
	import { leaveDays, listLeaves } from '#lib/calls/leave.js';
	import { latest } from '#lib/refresh.svelte.js';
	import type { CostedDay } from '#lib/leave/days.js';
	import { stopwatch } from '#lib/stopwatch.svelte.js';
	import { moveEntry } from '#lib/entry-actions.js';
	import { clampZoom, placeOverlapping, snapMinutes } from '#lib/calendar-layout.js';
	import { shiftDays, toTimeInput } from '#lib/datetime.js';
	import { formatHM, localDateKey, sameDay } from '#lib/utils.js';
	import { i18n } from '#lib/i18n/index.js';
	import type { TimerDialogRequest } from '#lib/appstate.svelte.js';
	import type { Activity, Customer, Project, TimeEntry } from '#lib/types.js';

	/**
	 * Week of the user's entries on a time axis (specs/009 US2–US4): blocks by
	 * start and duration, side by side where they overlap; drag to move (mouse
	 * and pen, 15-minute steps), right-click for the entry menu or, on free
	 * time, for a new entry or a timer from there. The time axis zooms (Ctrl +
	 * wheel, pinch, dragging the hour column, the page's buttons) so dense
	 * entries become readable; dragging free time or the middle mouse button
	 * pans; hovering an entry shows its whole content in a card.
	 */
	let {
		weekStart,
		projects,
		customers,
		activities,
		zoom = $bindable(1)
	}: {
		weekStart: Date;
		projects: Project[];
		customers: Customer[];
		activities: Activity[];
		/** Factor of the time axis, 1 = 44 px per hour (`clampZoom`). */
		zoom?: number;
	} = $props();

	const openEditModal = getContext<(entry: TimeEntry) => void>('openEditModal');
	const openNewEntryModal =
		getContext<(projectId?: string, startedAt?: number) => void>('openNewEntryModal');
	const openTimerDialog =
		getContext<(request?: Partial<TimerDialogRequest>) => void>('openTimerDialog');

	const BASE_HOUR_PX = 44;
	const hourPx = $derived(BASE_HOUR_PX * clampZoom(zoom));
	const pxPerMin = $derived(hourPx / 60);
	/** The smallest block, in pixels at every zoom. */
	const MIN_BLOCK_PX = 20;
	const DAY_MIN = 24 * 60;
	const STEP_MIN = 15;
	const MAX_BACK_MS = 24 * 60 * 60 * 1000;

	const days = $derived(
		Array.from(
			{ length: 7 },
			(_, i) => new Date(weekStart.getFullYear(), weekStart.getMonth(), weekStart.getDate() + i)
		)
	);

	const weekKeys = $derived(days.map((d) => localDateKey(d)));

	const loaded = latest(async () => {
		const [from, to] = [weekKeys[0], weekKeys[6]];
		const [entries, allDay, leaves] = await Promise.all([
			listEntries(weekStart, shiftDays(+weekStart, 7)),
			// The row above the hours: without it the week is still there.
			leaveDays(from, to).catch(() => []),
			listLeaves(from, to).catch(() => [])
		]);
		return { from, entries, allDay, leaves };
	});
	/** Null until the answer for this week is there; an older one stays while it loads again. */
	const week = $derived(loaded.value?.from === weekKeys[0] ? loaded.value : null);
	const entries = $derived(week?.entries ?? []);
	/** Days with an entry an agent changed last: their menu offers the undo (specs/013). */
	const agentDays = $derived(
		new Set(entries.filter((e) => e.agentVia).map((e) => localDateKey(new Date(e.startedAt))))
	);

	// The all-day row (specs/010 US3 scenario 6): leave, holidays, closures,
	// sickness per day, from the same day costs as the dialog.
	type Chip = {
		kind: 'leave' | 'requested' | 'closure' | 'holiday' | 'sick' | 'other';
		text: string;
	};

	function chipsOf(day: CostedDay | undefined): Chip[] {
		void i18n.locale;
		if (!day) return [];
		const { input, cost } = day;
		const half = (h: boolean, text: string) => (h ? `½ ${text}` : text);
		const chips: Chip[] = [];
		if (input.holiday) {
			chips.push({
				kind: 'holiday',
				text: half(input.holiday.half, input.holiday.name || i18n.t('attendance.absence.holiday'))
			});
		}
		if (input.absence && cost.absence > 0) {
			chips.push({
				kind: input.absence.type,
				text: half(
					input.absence.half,
					input.absence.type === 'sick'
						? i18n.t('attendance.absence.sick')
						: input.absence.note || i18n.t('attendance.absence.other')
				)
			});
		}
		if (input.closure && cost.closure > 0) {
			chips.push({
				kind: 'closure',
				text: half(input.closure.half, input.closure.note || i18n.t('attendance.absence.closure'))
			});
		}
		if (input.leave && cost.leave > 0) {
			const requested = input.leave.status === 'requested';
			chips.push({
				kind: requested ? 'requested' : 'leave',
				text: requested
					? half(input.leave.half, i18n.t('leave.requested.label'))
					: input.leave.half
						? i18n.t('calendar.half.vacation')
						: i18n.t('attendance.absence.vacation')
			});
		}
		return chips;
	}

	function allDayOf(key: string) {
		return {
			day: week?.allDay.find((d) => d.key === key),
			leave: week?.leaves.find((l) => l.from <= key && key <= l.to) ?? null
		};
	}

	function recordable(day: CostedDay | undefined) {
		if (!day) return false;
		const { input, cost } = day;
		return (
			input.employed &&
			input.workDay &&
			cost.capacity > 0 &&
			!input.leave &&
			cost.absence === 0 &&
			cost.closure < cost.capacity
		);
	}

	function sickable(day: CostedDay | undefined) {
		if (!day) return false;
		return day.input.employed && day.input.workDay && day.cost.capacity > 0 && !day.input.absence;
	}

	// Clock for the "now" line and the running timer block.
	let now = $state(Date.now());
	onMount(() => {
		const id = setInterval(() => (now = Date.now()), 30_000);
		return () => clearInterval(id);
	});

	/** Moves waiting for the refreshed list: shown at their new place already. */
	let pendingStarts = $state<Record<string, number>>({});

	function startOf(entry: TimeEntry) {
		return pendingStarts[entry.id] ?? entry.startedAt;
	}

	function minutesInDay(ts: number, day: Date) {
		return (ts - day.getTime()) / 60_000;
	}

	type Block = {
		entry: TimeEntry;
		top: number;
		height: number;
		col: number;
		cols: number;
		startMin: number;
		endMin: number;
	};

	/** Blocks per day column; an entry past midnight is cut at the end of its day. */
	const columns = $derived.by(() =>
		days.map((day) => {
			const mine = entries.filter((e) => sameDay(new Date(startOf(e)), day));
			const spans = mine.map((e) => {
				const startMin = Math.max(0, minutesInDay(startOf(e), day));
				const endMin = Math.min(DAY_MIN, startMin + e.durationSec / 60);
				return { e, startMin, endMin };
			});
			// A short entry still takes MIN_BLOCK_PX; zoomed in, that is fewer
			// minutes, so fewer neighbours have to share the column width.
			const minSpan = MIN_BLOCK_PX / pxPerMin;
			const placed = placeOverlapping(
				spans.map((s) => ({
					id: s.e.id,
					start: s.startMin,
					end: Math.max(s.endMin, s.startMin + minSpan)
				}))
			);
			const blocks: Block[] = spans.map((s) => {
				const p = placed.get(s.e.id) ?? { col: 0, cols: 1 };
				return {
					entry: s.e,
					top: s.startMin * pxPerMin,
					height: Math.max((s.endMin - s.startMin) * pxPerMin, MIN_BLOCK_PX),
					col: p.col,
					cols: p.cols,
					startMin: s.startMin,
					endMin: s.endMin
				};
			});
			const totalSec = mine.reduce((sum, e) => sum + e.durationSec, 0);
			return { day, blocks, totalSec };
		})
	);

	const weekTotalSec = $derived(columns.reduce((s, c) => s + c.totalSec, 0));

	/** The running timer as a growing block on its start day. */
	const runningBlock = $derived.by(() => {
		void now; // grows with the clock
		if (stopwatch.state === 'idle' || stopwatch.startedAt === null) return null;
		const start = stopwatch.startedAt;
		const dayIndex = days.findIndex((d) => sameDay(d, new Date(start)));
		if (dayIndex === -1) return null;
		const startMin = minutesInDay(start, days[dayIndex]);
		const endMin = Math.min(DAY_MIN, startMin + Math.max(stopwatch.elapsedMs(), 0) / 60_000);
		return {
			dayIndex,
			top: startMin * pxPerMin,
			height: Math.max((endMin - startMin) * pxPerMin, MIN_BLOCK_PX),
			label: toTimeInput(start)
		};
	});

	function projectOf(id: string) {
		return projects.find((p) => p.id === id);
	}
	function customerOf(entry: TimeEntry) {
		const project = projectOf(entry.projectId);
		return project?.customerId ? customers.find((c) => c.id === project.customerId) : undefined;
	}
	function colorOf(entry: TimeEntry) {
		return customerOf(entry)?.color ?? 'var(--wine)';
	}
	function activityOf(entry: TimeEntry) {
		return entry.activityId ? activities.find((a) => a.id === entry.activityId) : undefined;
	}
	function clockOf(min: number) {
		const m = Math.round(min);
		return `${String(Math.floor(m / 60) % 24).padStart(2, '0')}:${String(m % 60).padStart(2, '0')}`;
	}

	// ── Scrolling: start the view at the working morning ─────────────────────
	let scroller = $state<HTMLDivElement | null>(null);
	let body = $state<HTMLDivElement | null>(null);
	let grid = $state<HTMLDivElement | null>(null);
	let scrolledFor = '';
	$effect(() => {
		const key = weekStart.toDateString();
		if (!scroller || scrolledFor === key) return;
		scrolledFor = key;
		const starts = columns.flatMap((c) => c.blocks.map((b) => b.startMin));
		const first = starts.length ? Math.min(...starts) : 8 * 60;
		const target = Math.max(0, Math.min(first, 8 * 60) - 30) * pxPerMin;
		void tick().then(() => scroller?.scrollTo({ top: target }));
	});

	// ── Zoom: the minute under the pointer (or the middle) stays in place ───
	/** Where a zoom by wheel or pinch was aimed, in client pixels; else the middle. */
	let zoomAnchorY: number | null = null;
	let shownPxPerMin: number | null = null;
	$effect.pre(() => {
		const next = pxPerMin;
		const before = shownPxPerMin;
		const el = scroller;
		const content = body;
		if (!el || !content) return;
		shownPxPerMin = next;
		// The first layout is placed by the morning scroll above.
		if (before === null || next === before) return;
		const view = el.getBoundingClientRect();
		const y = zoomAnchorY !== null ? zoomAnchorY - view.top : el.clientHeight / 2;
		zoomAnchorY = null;
		// Still the old layout here: the body's top inside the scrolled content.
		const bodyTop = content.getBoundingClientRect().top - view.top + el.scrollTop;
		const minute = (el.scrollTop + y - bodyTop) / before;
		void tick().then(() => {
			el.scrollTop = minute * next + bodyTop - y;
		});
	});

	// Ctrl + wheel and the trackpad's pinch (a wheel event with ctrlKey) zoom
	// the time axis instead of the page; not passive, so the page stays.
	$effect(() => {
		const el = scroller;
		if (!el) return;
		const onWheel = (e: WheelEvent) => {
			if (!e.ctrlKey && !e.metaKey) return;
			e.preventDefault();
			const delta = e.deltaMode === 1 ? e.deltaY * 20 : e.deltaY;
			const next = clampZoom(clampZoom(zoom) * Math.exp(-delta * 0.002));
			if (next === clampZoom(zoom)) return;
			zoomAnchorY = e.clientY;
			preview = null;
			zoom = Math.round(next * 100) / 100;
		};
		el.addEventListener('wheel', onWheel, { passive: false });
		return () => el.removeEventListener('wheel', onWheel);
	});

	// ── Preview card on hover ──────────────────────────────────────────────────
	/** The entry whose card is open; none while dragging. */
	let preview = $state<string | null>(null);

	// ── Drag to move (specs/009 US4) ──────────────────────────────────────────
	type Drag = {
		entry: TimeEntry;
		pointerId: number;
		x: number;
		y: number;
		grabMin: number;
		active: boolean;
		dayIndex: number;
		startMin: number;
	};
	let drag = $state<Drag | null>(null);
	let suppressClick = false;

	function onBlockPointerDown(e: PointerEvent, block: Block, dayIndex: number) {
		// Touch scrolls the week and long-presses for the menu; drag is for mouse and pen.
		if (e.button !== 0 || e.pointerType === 'touch') return;
		if ((e.target as HTMLElement).closest('button')) return;
		preview = null;
		const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
		drag = {
			entry: block.entry,
			pointerId: e.pointerId,
			x: e.clientX,
			y: e.clientY,
			grabMin: (e.clientY - rect.top) / pxPerMin,
			active: false,
			dayIndex,
			startMin: block.startMin
		};
	}

	function onWindowPointerMove(e: PointerEvent) {
		if (!drag || e.pointerId !== drag.pointerId || !grid) return;
		if (!drag.active && Math.hypot(e.clientX - drag.x, e.clientY - drag.y) < 5) return;
		drag.active = true;
		const rect = grid.getBoundingClientRect();
		const colWidth = rect.width / 7;
		drag.dayIndex = Math.min(6, Math.max(0, Math.floor((e.clientX - rect.left) / colWidth)));
		const durationMin = Math.min(drag.entry.durationSec / 60, DAY_MIN - STEP_MIN);
		const raw = (e.clientY - rect.top) / pxPerMin - drag.grabMin;
		drag.startMin = Math.min(
			Math.max(0, snapMinutes(raw, STEP_MIN)),
			DAY_MIN - Math.max(durationMin, STEP_MIN)
		);
	}

	async function onWindowPointerUp(e: PointerEvent) {
		const d = drag;
		if (!d || e.pointerId !== d.pointerId) return;
		drag = null;
		if (!d.active) return;
		suppressClick = true;
		setTimeout(() => (suppressClick = false), 0);
		const day = days[d.dayIndex];
		const startedAt = new Date(
			day.getFullYear(),
			day.getMonth(),
			day.getDate(),
			Math.floor(d.startMin / 60),
			d.startMin % 60
		).getTime();
		if (startedAt === d.entry.startedAt) return;
		pendingStarts[d.entry.id] = startedAt;
		try {
			await moveEntry(d.entry, startedAt);
		} finally {
			delete pendingStarts[d.entry.id];
		}
	}

	type Handler<E extends Event> = ((e: E) => void) | undefined;
	/** Our handler after the menu trigger's own one (long-press, keys). */
	function chain<E extends Event>(theirs: unknown, ours: (e: E) => void) {
		return (e: E) => {
			(theirs as Handler<E>)?.(e);
			ours(e);
		};
	}

	function onWindowKeydown(e: KeyboardEvent) {
		if (e.key === 'Escape' && drag) drag = null;
	}

	/** Alt+arrows move a focused entry: ←/→ a day, ↑/↓ 15 minutes. */
	function onBlockKeydown(e: KeyboardEvent, entry: TimeEntry) {
		if (e.key === 'Enter') {
			e.preventDefault();
			openEditModal(entry);
			return;
		}
		if (!e.altKey) return;
		const step: Record<string, () => number> = {
			ArrowLeft: () => shiftDays(entry.startedAt, -1),
			ArrowRight: () => shiftDays(entry.startedAt, 1),
			ArrowUp: () => entry.startedAt - STEP_MIN * 60_000,
			ArrowDown: () => entry.startedAt + STEP_MIN * 60_000
		};
		const next = step[e.key];
		if (!next) return;
		e.preventDefault();
		void moveEntry(entry, next());
	}

	// ── Free time: right-click / double-click ─────────────────────────────────
	/** Instant under the pointer in a day column, on the 15-minute step. */
	let slotTs = $state<number | null>(null);

	function slotAt(e: MouseEvent, day: Date): number {
		const col = e.currentTarget as HTMLElement;
		const y = e.clientY - col.getBoundingClientRect().top;
		const min = Math.min(
			Math.max(0, Math.floor(y / pxPerMin / STEP_MIN) * STEP_MIN),
			DAY_MIN - STEP_MIN
		);
		return new Date(
			day.getFullYear(),
			day.getMonth(),
			day.getDate(),
			Math.floor(min / 60),
			min % 60
		).getTime();
	}

	const slotCanStartTimer = $derived(
		slotTs !== null &&
			stopwatch.state === 'idle' &&
			slotTs <= Date.now() &&
			slotTs >= Date.now() - MAX_BACK_MS
	);

	// ── Zoom on the axis, like a chart: drag the hour column ──────────────────
	// Down stretches, up shrinks, around the minute where the drag began; a
	// double click goes back to 100 %. Mouse and pen only: on a touch screen the
	// column scrolls as before and pinch zooms.
	let axisDrag = $state<{ pointerId: number; y: number; zoom: number } | null>(null);

	function onAxisPointerDown(e: PointerEvent) {
		if (e.button !== 0 || e.pointerType === 'touch') return;
		e.preventDefault();
		(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
		axisDrag = { pointerId: e.pointerId, y: e.clientY, zoom: clampZoom(zoom) };
		preview = null;
	}

	function onAxisPointerMove(e: PointerEvent) {
		const a = axisDrag;
		if (!a || e.pointerId !== a.pointerId) return;
		const next = Math.round(clampZoom(a.zoom * Math.exp((e.clientY - a.y) * 0.01)) * 100) / 100;
		if (next === clampZoom(zoom)) return;
		zoomAnchorY = a.y;
		zoom = next;
	}

	function onAxisPointerUp(e: PointerEvent) {
		if (axisDrag?.pointerId === e.pointerId) axisDrag = null;
	}

	function onAxisDoubleClick(e: MouseEvent) {
		zoomAnchorY = e.clientY;
		zoom = 1;
	}

	// ── Pan: drag free time (left button) or anything (middle button) ────────
	// A block is still dragged by its entry; a press without movement stays a
	// click, so double click and the menus on free time keep working.
	type Pan = {
		pointerId: number;
		x: number;
		y: number;
		left: number;
		top: number;
		active: boolean;
	};
	let pan = $state<Pan | null>(null);

	$effect(() => {
		const el = scroller;
		if (!el) return;
		const start = (e: PointerEvent, active: boolean) => {
			pan = {
				pointerId: e.pointerId,
				x: e.clientX,
				y: e.clientY,
				left: el.scrollLeft,
				top: el.scrollTop,
				active
			};
			if (active) {
				el.setPointerCapture(e.pointerId);
				preview = null;
			}
		};
		const onDown = (e: PointerEvent) => {
			if (e.pointerType === 'touch' || pan || drag || axisDrag) return;
			if (e.button === 1) {
				// Before the blocks and the menus see it: the middle button only pans.
				e.preventDefault();
				e.stopPropagation();
				start(e, true);
				return;
			}
			const target = e.target as HTMLElement;
			if (e.button !== 0 || !target.closest('.cw__col')) return;
			if (target.closest('.cw__block, button, a, input')) return;
			start(e, false);
		};
		const onMove = (e: PointerEvent) => {
			const p = pan;
			if (!p || e.pointerId !== p.pointerId) return;
			if (!p.active) {
				if (Math.hypot(e.clientX - p.x, e.clientY - p.y) < 5) return;
				p.active = true;
				el.setPointerCapture(e.pointerId);
				window.getSelection()?.removeAllRanges();
				preview = null;
			}
			el.scrollLeft = p.left - (e.clientX - p.x);
			el.scrollTop = p.top - (e.clientY - p.y);
		};
		const onUp = (e: PointerEvent) => {
			const p = pan;
			if (!p || e.pointerId !== p.pointerId) return;
			pan = null;
			if (p.active) {
				suppressClick = true;
				setTimeout(() => (suppressClick = false), 0);
			}
		};
		// Without these, Windows starts its autoscroll and Linux pastes.
		const noMiddle = (e: MouseEvent) => {
			if (e.button === 1) e.preventDefault();
		};
		el.addEventListener('pointerdown', onDown, { capture: true });
		window.addEventListener('pointermove', onMove);
		window.addEventListener('pointerup', onUp);
		window.addEventListener('pointercancel', onUp);
		el.addEventListener('mousedown', noMiddle, { capture: true });
		el.addEventListener('auxclick', noMiddle, { capture: true });
		return () => {
			el.removeEventListener('pointerdown', onDown, { capture: true });
			window.removeEventListener('pointermove', onMove);
			window.removeEventListener('pointerup', onUp);
			window.removeEventListener('pointercancel', onUp);
			el.removeEventListener('mousedown', noMiddle, { capture: true });
			el.removeEventListener('auxclick', noMiddle, { capture: true });
		};
	});

	const nowMin = $derived.by(() => {
		const today = days.findIndex((d) => sameDay(d, new Date(now)));
		return today === -1 ? null : { dayIndex: today, min: minutesInDay(now, days[today]) };
	});
</script>

<svelte:window
	onpointermove={onWindowPointerMove}
	onpointerup={onWindowPointerUp}
	onkeydown={onWindowKeydown}
/>

{#snippet entryPreview(entry: TimeEntry, color: string)}
	{const project = $derived(projectOf(entry.projectId))}
	{const customer = $derived(customerOf(entry))}
	{const activity = $derived(activityOf(entry))}
	{const start = $derived(startOf(entry))}
	<div class="cw-preview" style="--c:{color}" data-testid="calendar-preview">
		<div class="cw-preview__head">
			<div class="cw-preview__project">{project?.title ?? '—'}</div>
			{#if customer}<div class="cw-preview__customer">{customer.name}</div>{/if}
		</div>
		<div class="cw-preview__time">
			{toTimeInput(start)}–{toTimeInput(start + entry.durationSec * 1000)}
			<span class="cw-preview__duration">{formatHM(entry.durationSec)} h</span>
		</div>
		{#if activity}
			<div class="cw-preview__activity">
				<span class="cw-preview__dot" style="background:{activity.color}"></span>{activity.name}
			</div>
		{/if}
		{#if entry.description}
			<p class="cw-preview__desc">{entry.description}</p>
		{/if}
		<div class="cw-preview__tags">
			<span class="cw-preview__tag">
				{entry.billable ? i18n.t('entry.billable') : i18n.t('common.internal')}
			</span>
			{#if entry.documentCount}
				<span class="cw-preview__tag">{i18n.t('documents.count', { n: entry.documentCount })}</span>
			{/if}
			<AgentMarker via={entry.agentVia} />
		</div>
		<div class="cw-preview__hint">{i18n.t('calendar.dragHint')}</div>
	</div>
{/snippet}

{#if loaded.error}
	<div class="card" style="padding:16px;color:var(--danger);font-size:13px;margin-bottom:12px">
		{i18n.t('attendance.error.load', { message: errorText(loaded.error) })}
	</div>
{/if}

<div
	class={[
		'cw card',
		{ 'cw--dragging': drag?.active, 'cw--panning': pan?.active, 'cw--axis-zoom': axisDrag }
	]}
	data-testid="calendar-week"
	aria-busy={!week}
>
	<div class="cw__scroll" bind:this={scroller}>
		<!-- Inside the scroller: the header scrolls sideways with the days and stays on top. -->
		<div class="cw__top">
			<div class="cw__head">
				<div class="cw__gutter-head">
					<span class="cw__week-total" title={i18n.t('calendar.weekTotal')}>
						<span>Σ</span><span>{formatHM(weekTotalSec)} h</span>
					</span>
				</div>
				{#each columns as col (col.day.getTime())}
					{const isToday = $derived(sameDay(col.day, new Date(now)))}
					<div class={['cw__day-head', { 'cw__day-head--today': isToday }]}>
						<span class="cw__wd">{i18n.weekdayShortNames()[col.day.getDay()]}</span>
						<span class="cw__dn">{col.day.getDate()}</span>
						<span class="cw__dt" title={i18n.t('calendar.dayTotal')}>
							{col.totalSec > 0 ? `${formatHM(col.totalSec)} h` : ''}
						</span>
					</div>
				{/each}
			</div>

			<div class="cw__allday" data-testid="calendar-allday">
				<div class="cw__allday-label">{i18n.t('leave.week.allDay')}</div>
				{#each weekKeys as key (key)}
					{const info = $derived(allDayOf(key))}
					<ContextMenu.Root>
						<ContextMenu.Trigger>
							{#snippet child({ props })}
								<div
									{...props}
									class="cw__allday-cell"
									data-testid="calendar-allday-day"
									data-date={key}
								>
									{#each chipsOf(info.day) as chip, i (i)}
										<span class="cw__chip cw__chip--{chip.kind}" data-testid="calendar-allday-chip">
											{chip.text}
										</span>
									{/each}
								</div>
							{/snippet}
						</ContextMenu.Trigger>
						<ContextMenu.Content class="min-w-52" data-testid="calendar-allday-menu">
							<LeaveDayItems
								day={key}
								leave={info.leave}
								canRecord={recordable(info.day)}
								canSick={sickable(info.day)}
								separator={false}
							/>
							{#if agentDays.has(key)}
								<ContextMenu.Separator />
								<ContextMenu.Item
									data-testid="agent-revert-day"
									onSelect={() => revertAgentDay(key)}
								>
									{i18n.t('agent.revertDay')}
								</ContextMenu.Item>
							{/if}
						</ContextMenu.Content>
					</ContextMenu.Root>
				{/each}
			</div>
		</div>
		<div class="cw__body" style="height:{24 * hourPx}px" bind:this={body}>
			<div
				class="cw__gutter"
				role="slider"
				tabindex="-1"
				aria-orientation="vertical"
				aria-label={i18n.t('calendar.zoom.axis')}
				aria-valuemin={75}
				aria-valuemax={800}
				aria-valuenow={Math.round(clampZoom(zoom) * 100)}
				title={i18n.t('calendar.zoom.axis')}
				data-testid="calendar-axis"
				onpointerdown={onAxisPointerDown}
				onpointermove={onAxisPointerMove}
				onpointerup={onAxisPointerUp}
				onpointercancel={onAxisPointerUp}
				ondblclick={onAxisDoubleClick}
			>
				{#each Array.from({ length: 24 }, (_, h) => h) as h (h)}
					<div class="cw__hour-label" style="top:{h * hourPx}px">
						{h === 0 ? '' : `${String(h).padStart(2, '0')}:00`}
					</div>
				{/each}
			</div>

			<div class="cw__grid" bind:this={grid}>
				{#each columns as col, dayIndex (col.day.getTime())}
					<ContextMenu.Root>
						<ContextMenu.Trigger>
							{#snippet child({ props })}
								<div
									{...props}
									class={[
										'cw__col',
										{ 'cw__col--weekend': col.day.getDay() === 0 || col.day.getDay() === 6 }
									]}
									data-testid="calendar-day-{dayIndex}"
									role="presentation"
									oncontextmenucapture={(e) => (slotTs = slotAt(e, col.day))}
									ondblclick={(e) => {
										if ((e.target as HTMLElement).closest('.cw__block')) return;
										openNewEntryModal(undefined, slotAt(e, col.day));
									}}
								>
									{#each Array.from({ length: 24 }, (_, h) => h) as h (h)}
										<div class="cw__hour-line" style="top:{h * hourPx}px"></div>
									{/each}

									{#each col.blocks as block (block.entry.id)}
										{const color = $derived(colorOf(block.entry))}
										{const project = $derived(projectOf(block.entry.projectId))}
										{const isDragged = $derived(drag?.active && drag.entry.id === block.entry.id)}
										<!-- Stops the right-click here: the column's own menu is for free time. -->
										<div
											class="cw__block-wrap"
											role="presentation"
											oncontextmenu={(e) => {
												e.stopPropagation();
												preview = null;
											}}
										>
											<EntryContextMenu entry={block.entry}>
												{#snippet trigger({ props: blockProps })}
													<HoverCard.Root
														openDelay={350}
														closeDelay={80}
														bind:open={
															() => preview === block.entry.id && !drag,
															(open) => {
																if (open && !drag) preview = block.entry.id;
																else if (!open && preview === block.entry.id) preview = null;
															}
														}
													>
														<HoverCard.Trigger>
															{#snippet child({ props: hoverProps })}
																{const triggerProps = $derived(mergeProps(blockProps, hoverProps))}
																<div
																	{...triggerProps}
																	class={[
																		'cw__block',
																		{
																			'cw__block--dragged': isDragged,
																			'cw__block--internal': !block.entry.billable
																		}
																	]}
																	role="button"
																	tabindex="0"
																	data-testid="calendar-entry"
																	data-entry-id={block.entry.id}
																	aria-label="{clockOf(block.startMin)}–{clockOf(
																		block.endMin
																	)} {project?.title ?? ''} {block.entry.description}"
																	style="top:{block.top}px;height:{block.height}px;left:calc({(block.col /
																		block.cols) *
																		100}% + 2px);width:calc({100 / block.cols}% - 4px);--c:{color}"
																	onpointerdown={chain<PointerEvent>(
																		triggerProps.onpointerdown,
																		(e) => onBlockPointerDown(e, block, dayIndex)
																	)}
																	onclick={chain<MouseEvent>(triggerProps.onclick, () => {
																		if (suppressClick) return;
																		preview = null;
																		openEditModal(block.entry);
																	})}
																	onkeydown={chain<KeyboardEvent>(triggerProps.onkeydown, (e) =>
																		onBlockKeydown(e, block.entry)
																	)}
																>
																	<div class="cw__block-time">
																		{clockOf(block.startMin)}–{clockOf(block.endMin)}
																		<AgentMarker via={block.entry.agentVia} compact />
																	</div>
																	<div class="cw__block-title">{project?.title ?? '—'}</div>
																	{#if block.entry.description && block.height > 44}
																		<div class="cw__block-desc">{block.entry.description}</div>
																	{/if}
																</div>
															{/snippet}
														</HoverCard.Trigger>
														<HoverCard.Content
															side="right"
															align="start"
															sideOffset={6}
															collisionPadding={12}
															class="w-80 overflow-hidden p-0"
														>
															{@render entryPreview(block.entry, color)}
														</HoverCard.Content>
													</HoverCard.Root>
												{/snippet}
											</EntryContextMenu>
										</div>
									{/each}

									{#if runningBlock && runningBlock.dayIndex === dayIndex}
										<button
											type="button"
											class="cw__running"
											data-testid="calendar-running"
											style="top:{runningBlock.top}px;height:{runningBlock.height}px"
											onclick={() => openTimerDialog()}
										>
											{runningBlock.label} · {i18n.t('calendar.running')}
										</button>
									{/if}

									{#if drag?.active && drag.dayIndex === dayIndex}
										<div
											class="cw__ghost"
											data-testid="calendar-drag-ghost"
											style="top:{drag.startMin * pxPerMin}px;height:{Math.max(
												(drag.entry.durationSec / 60) * pxPerMin,
												MIN_BLOCK_PX
											)}px"
										>
											{clockOf(drag.startMin)}
										</div>
									{/if}

									{#if nowMin && nowMin.dayIndex === dayIndex}
										<div class="cw__now" style="top:{nowMin.min * pxPerMin}px"></div>
									{/if}
								</div>
							{/snippet}
						</ContextMenu.Trigger>
						<ContextMenu.Content class="min-w-52" data-testid="calendar-slot-menu">
							{#if slotTs !== null}
								{const ts = $derived(slotTs)}
								<ContextMenu.Item
									data-testid="slot-new-entry"
									onSelect={() => openNewEntryModal(undefined, ts)}
								>
									{i18n.t('calendar.slot.newEntry', { time: toTimeInput(ts) })}
								</ContextMenu.Item>
								<ContextMenu.Item
									data-testid="slot-start-timer"
									disabled={!slotCanStartTimer}
									onSelect={() => openTimerDialog({ startedAt: ts })}
								>
									{i18n.t('calendar.slot.startTimer', { time: toTimeInput(ts) })}
								</ContextMenu.Item>
							{/if}
						</ContextMenu.Content>
					</ContextMenu.Root>
				{/each}
			</div>
		</div>
	</div>

	{#if weekTotalSec === 0 && !runningBlock}
		<div class="cw__empty">{i18n.t('calendar.noEntries')}</div>
	{/if}
</div>

<style>
	.cw {
		padding: 0;
		overflow: hidden;
		position: relative;
	}

	.cw__top {
		position: sticky;
		top: 0;
		z-index: 6;
		min-width: 640px;
	}

	.cw__head {
		display: grid;
		grid-template-columns: 52px repeat(7, minmax(0, 1fr));
		border-bottom: 1px solid var(--line);
		background: var(--white);
	}

	.cw__allday {
		display: grid;
		grid-template-columns: 52px repeat(7, minmax(0, 1fr));
		border-bottom: 1px solid var(--line);
		background: var(--paper);
	}

	.cw__allday-label {
		font-size: 10px;
		color: var(--mute);
		text-align: center;
		padding: 6px 2px;
		align-self: center;
	}

	.cw__allday-cell {
		min-height: 26px;
		padding: 3px 4px;
		border-left: 1px solid var(--line);
		display: flex;
		flex-direction: column;
		gap: 2px;
		cursor: context-menu;
	}

	.cw__chip {
		font-size: 10px;
		font-weight: 600;
		line-height: 1.3;
		padding: 2px 6px;
		border-radius: 4px;
		border: 1px solid;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.cw__chip--leave {
		background: var(--teal-tint);
		border-color: var(--teal-soft);
		color: var(--teal);
	}

	.cw__chip--requested {
		background: repeating-linear-gradient(135deg, var(--teal-tint) 0 4px, var(--white) 4px 8px);
		border-color: var(--teal-soft);
		border-style: dashed;
		color: var(--teal);
	}

	.cw__chip--closure {
		background: #e4f3e8;
		border-color: #8cc79f;
		color: #2e7d4f;
	}

	.cw__chip--holiday {
		background: var(--wine-tint);
		border-color: var(--wine-soft);
		color: var(--wine);
	}

	.cw__chip--sick {
		background: #fef3e2;
		border-color: #e8c47a;
		color: var(--warning);
	}

	.cw__chip--other {
		background: var(--paper-2);
		border-color: var(--line-strong);
		color: var(--slate);
	}

	.cw__gutter-head {
		display: flex;
		align-items: flex-end;
		justify-content: center;
		padding-bottom: 6px;
	}

	.cw__week-total {
		display: flex;
		flex-direction: column;
		align-items: center;
		line-height: 1.3;
		white-space: nowrap;
		font-family: var(--font-mono);
		font-size: 10px;
		font-weight: 700;
		color: var(--slate);
	}

	.cw__day-head {
		display: flex;
		flex-direction: column;
		align-items: center;
		padding: 8px 0 6px;
		border-left: 1px solid var(--line);
		gap: 1px;
	}

	.cw__wd {
		font-size: 10px;
		font-weight: 700;
		text-transform: uppercase;
		letter-spacing: 0.06em;
		color: var(--mute);
	}

	.cw__dn {
		font-size: 17px;
		font-weight: 700;
		color: var(--ink);
		line-height: 1.2;
	}

	.cw__day-head--today .cw__dn {
		color: var(--wine);
	}

	.cw__dt {
		font-family: var(--font-mono);
		font-size: 10px;
		color: var(--slate);
		min-height: 13px;
	}

	.cw__scroll {
		/* The header (about 90 px) scrolls in here too. */
		max-height: max(510px, calc(100vh - 240px));
		overflow: auto;
	}

	.cw__body {
		display: grid;
		grid-template-columns: 52px minmax(0, 1fr);
		position: relative;
		min-width: 640px;
	}

	.cw__gutter {
		position: relative;
		cursor: ns-resize;
		user-select: none;
	}

	.cw--panning,
	.cw--panning :global(*) {
		cursor: grabbing !important;
		user-select: none;
	}

	.cw--axis-zoom,
	.cw--axis-zoom :global(*) {
		cursor: ns-resize !important;
		user-select: none;
	}

	.cw__hour-label {
		position: absolute;
		right: 6px;
		transform: translateY(-50%);
		font-size: 10px;
		font-family: var(--font-mono);
		color: var(--mute);
	}

	.cw__grid {
		display: grid;
		grid-template-columns: repeat(7, minmax(0, 1fr));
		position: relative;
	}

	.cw__col {
		position: relative;
		border-left: 1px solid var(--line);
		height: 100%;
	}

	.cw__col--weekend {
		background: var(--paper);
	}

	.cw__hour-line {
		position: absolute;
		left: 0;
		right: 0;
		border-top: 1px solid var(--line);
		opacity: 0.6;
		pointer-events: none;
	}

	.cw__block {
		position: absolute;
		box-sizing: border-box;
		border-radius: var(--r-2);
		border: 1px solid color-mix(in srgb, var(--c) 45%, transparent);
		border-left: 3px solid var(--c);
		background: color-mix(in srgb, var(--c) 14%, var(--white));
		padding: 2px 5px;
		overflow: hidden;
		cursor: grab;
		font-size: 11px;
		line-height: 1.25;
		color: var(--ink);
		user-select: none;
		z-index: 1;
		transition: box-shadow 120ms;
	}

	.cw__block:hover,
	.cw__block:focus-visible {
		box-shadow: 0 2px 8px rgba(0, 0, 0, 0.12);
		z-index: 2;
		outline: none;
	}

	.cw__block:focus-visible {
		box-shadow: 0 0 0 2px var(--wine);
	}

	.cw__block--internal {
		background: repeating-linear-gradient(
			-45deg,
			color-mix(in srgb, var(--c) 10%, var(--white)),
			color-mix(in srgb, var(--c) 10%, var(--white)) 6px,
			color-mix(in srgb, var(--c) 18%, var(--white)) 6px,
			color-mix(in srgb, var(--c) 18%, var(--white)) 12px
		);
	}

	.cw__block--dragged {
		opacity: 0.35;
	}

	.cw--dragging .cw__block {
		cursor: grabbing;
	}

	.cw__block-time {
		font-family: var(--font-mono);
		font-size: 10px;
		color: var(--slate);
		white-space: nowrap;
	}

	.cw__block-title {
		font-weight: 700;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	.cw__block-desc {
		color: var(--slate);
		overflow: hidden;
		display: -webkit-box;
		-webkit-line-clamp: 3;
		line-clamp: 3;
		-webkit-box-orient: vertical;
	}

	.cw__ghost {
		position: absolute;
		left: 2px;
		right: 2px;
		border: 2px dashed var(--wine);
		border-radius: var(--r-2);
		background: color-mix(in srgb, var(--wine) 8%, transparent);
		font-family: var(--font-mono);
		font-size: 10px;
		font-weight: 700;
		color: var(--wine);
		padding: 2px 5px;
		pointer-events: none;
		z-index: 3;
	}

	.cw__running {
		position: absolute;
		left: 2px;
		right: 2px;
		border: 1px dashed var(--wine);
		border-radius: var(--r-2);
		background: color-mix(in srgb, var(--wine) 10%, var(--white));
		color: var(--wine);
		font-size: 10px;
		font-weight: 700;
		text-align: left;
		padding: 2px 5px;
		cursor: pointer;
		z-index: 1;
		overflow: hidden;
	}

	.cw__now {
		position: absolute;
		left: 0;
		right: 0;
		border-top: 2px solid var(--danger);
		z-index: 4;
		pointer-events: none;
	}

	.cw__now::before {
		content: '';
		position: absolute;
		left: -4px;
		top: -5px;
		width: 8px;
		height: 8px;
		border-radius: 50%;
		background: var(--danger);
	}

	.cw__empty {
		position: absolute;
		left: 50%;
		top: 50%;
		transform: translate(-50%, -50%);
		background: var(--white);
		border: 1px solid var(--line);
		border-radius: var(--r-2);
		padding: 8px 14px;
		font-size: 12px;
		color: var(--slate);
		pointer-events: none;
	}

	@media (max-width: 720px) {
		.cw__scroll {
			max-height: calc(100vh - 170px);
		}
	}

	/* The preview card is portaled to the body; these classes are scoped all the same. */
	.cw-preview {
		border-left: 4px solid var(--c);
		padding: 10px 12px;
		display: flex;
		flex-direction: column;
		gap: 6px;
		font-size: 12px;
		line-height: 1.4;
		color: var(--ink);
	}

	.cw-preview__project {
		font-weight: 700;
		font-size: 13px;
	}

	.cw-preview__customer {
		color: var(--slate);
		font-size: 11px;
	}

	.cw-preview__time {
		font-family: var(--font-mono);
		font-size: 11px;
		color: var(--slate);
		display: flex;
		gap: 8px;
	}

	.cw-preview__duration {
		font-weight: 700;
		color: var(--ink);
	}

	.cw-preview__activity {
		display: flex;
		align-items: center;
		gap: 6px;
		font-size: 11px;
		color: var(--slate);
	}

	.cw-preview__dot {
		width: 8px;
		height: 8px;
		border-radius: 50%;
		flex: none;
	}

	.cw-preview__desc {
		margin: 0;
		font-size: 12px;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
		max-height: 16em;
		overflow: hidden;
		display: -webkit-box;
		-webkit-line-clamp: 11;
		line-clamp: 11;
		-webkit-box-orient: vertical;
	}

	.cw-preview__tags {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 4px;
	}

	.cw-preview__tag {
		font-size: 10px;
		font-weight: 600;
		padding: 1px 6px;
		border-radius: 4px;
		background: var(--paper-2);
		color: var(--slate);
	}

	.cw-preview__hint {
		font-size: 10px;
		color: var(--mute);
		border-top: 1px solid var(--line);
		padding-top: 6px;
	}
</style>
