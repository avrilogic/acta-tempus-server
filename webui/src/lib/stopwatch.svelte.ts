import { Code, ConnectError } from '@connectrpc/connect';
import { errorMessage } from '#lib/api.js';
import { i18n } from '#lib/i18n/index.js';
import {
	getTimer,
	liveEvents,
	pauseTimer,
	resumeTimer,
	startTimer,
	stopTimer,
	switchTimer,
	undoSwitch,
	updateTimer,
	type LiveEvent,
	type Snapshot,
	type TimerDetails
} from './calls/timer.js';
import type { TimerState } from './types.js';

/**
 * Client view of the server-side timer (lib/calls/timer.ts). The state comes
 * from the server and stays in sync across tabs and devices through the live
 * subscription (`connectLive`) — start on the desktop, stop on the phone. Only
 * the ticking is computed locally, corrected by the server's clock offset.
 */

let _timer = $state<TimerState | null>(null);
/** Project picked while idle; the start button uses it. */
let _draftProjectId = $state<string | null>(null);
let _error = $state<string | null>(null);
/** Server clock minus client clock, so a wrong device clock does not skew the display. */
let _offsetMs = 0;
let _errorTimer: ReturnType<typeof setTimeout> | undefined;

function apply(snapshot: Snapshot) {
	_offsetMs = snapshot.serverNow - Date.now();
	// A snapshot from a slower event must not undo a newer mutation result.
	if (snapshot.timer && _timer && snapshot.timer.version < _timer.version) return;
	_timer = snapshot.timer;
}

function showError(err: unknown) {
	_error = errorMessage(err, i18n.t('timer.failed'));
	clearTimeout(_errorTimer);
	_errorTimer = setTimeout(() => (_error = null), 5000);
}

/** Runs a timer mutation; on failure (e.g. changed on another device) shows the current state. */
async function run(op: () => Promise<Snapshot>): Promise<void> {
	try {
		apply(await op());
	} catch (err) {
		showError(err);
		await refreshTimer();
	}
}

export async function refreshTimer(): Promise<void> {
	try {
		const snapshot = await getTimer();
		_timer = null; // the server's answer wins, even with a lower version
		apply(snapshot);
	} catch {
		// offline: keep showing the last known state
	}
}

export const stopwatch = {
	get state(): 'idle' | 'running' | 'paused' {
		return _timer?.state ?? 'idle';
	},
	get projectId() {
		return _timer?.projectId ?? _draftProjectId;
	},
	get activityId() {
		return _timer?.activityId ?? null;
	},
	get description() {
		return _timer?.description ?? '';
	},
	/** null: the project's default when stopping. */
	get billable() {
		return _timer?.billable ?? null;
	},
	/** First start of the running or paused timer, epoch ms. */
	get startedAt() {
		return _timer?.startedAt ?? null;
	},
	/** Server time now, epoch ms — start times are checked against it. */
	serverNow() {
		return Date.now() + _offsetMs;
	},
	/** Last failed action, cleared after a few seconds. */
	get error() {
		return _error;
	},
	elapsedMs() {
		if (!_timer) return 0;
		const segment =
			_timer.segmentStartedAt === null ? 0 : Date.now() + _offsetMs - _timer.segmentStartedAt;
		return _timer.accumulatedMs + Math.max(0, segment);
	},
	/**
	 * Starts the timer, optionally in the past (specs/008 US3). Resolves to true
	 * when it runs; on failure the error shows in the timer and it stays idle.
	 */
	async start(projectId: string, opts: TimerDetails = {}): Promise<boolean> {
		try {
			apply(await startTimer(projectId, opts));
			return true;
		} catch (err) {
			showError(err);
			await refreshTimer();
			return false;
		}
	},
	pause() {
		const t = _timer;
		if (t) return run(() => pauseTimer(t.version));
	},
	resume() {
		const t = _timer;
		if (t) return run(() => resumeTimer(t.version));
	},
	toggle() {
		if (_timer?.state === 'running') return this.pause();
		if (_timer?.state === 'paused') return this.resume();
	},
	/**
	 * Ends the timer and books it, one entry per run segment (specs/012 R2);
	 * resolves to the booked entries (the last one is `entry`), or null on failure.
	 */
	async stop() {
		const t = _timer;
		if (!t) return null;
		try {
			const { entries, serverNow } = await stopTimer(t.version);
			const entry = entries.at(-1)!;
			_offsetMs = serverNow - Date.now();
			_timer = null;
			_draftProjectId = entry.projectId;
			return { entry, entries };
		} catch (err) {
			showError(err);
			await refreshTimer();
			return null;
		}
	},
	/**
	 * Books the running task up to now and starts `projectId` at the same
	 * instant (specs/012 R1). Resolves to the booked entries, or null on
	 * failure (the error shows in the timer).
	 */
	async switchTo(projectId: string, details: TimerDetails = {}) {
		const t = _timer;
		if (!t) return null;
		try {
			const result = await switchTimer(t.version, projectId, details);
			apply(result);
			return { entries: result.entries, previous: t };
		} catch (err) {
			showError(err);
			await refreshTimer();
			return null;
		}
	},
	/** Takes the last switch back (R3); throws when that is no longer possible. */
	async undoSwitch(): Promise<void> {
		const t = _timer;
		if (!t) throw new Error(i18n.t('timer.switch.undoGone'));
		try {
			const result = await undoSwitch(t.version);
			_timer = null; // the restored state may carry any version
			apply(result);
		} catch (err) {
			await refreshTimer();
			throw err;
		}
	},
	setMeta(meta: { projectId?: string; activityId?: string | null; description?: string }) {
		const t = _timer;
		if (!t) {
			if (meta.projectId !== undefined) _draftProjectId = meta.projectId;
			return;
		}
		return run(() => updateTimer(t.version, meta));
	},
	/**
	 * Changes the running or paused timer, start time included (specs/008).
	 * Throws on failure (e.g. a start in the future) so a dialog can show it;
	 * the current state is reloaded either way.
	 */
	async update(meta: TimerDetails): Promise<void> {
		const t = _timer;
		if (!t) return;
		try {
			apply(await updateTimer(t.version, meta));
		} catch (err) {
			await refreshTimer();
			throw err;
		}
	}
};

/** Longest wait between two attempts to open the live stream again. */
const RECONNECT_MAX_MS = 30_000;
/** A stream that lived this long was a good one: the next wait starts small again. */
const STABLE_MS = 10_000;

/** Doubles from 1 s, half of it random, so the pages of a pod do not return at once. */
function reconnectDelay(attempt: number): number {
	return Math.min(RECONNECT_MAX_MS, 1000 * 2 ** attempt) * (0.5 + Math.random() / 2);
}

/**
 * Live updates for this user: timer snapshots, and callbacks when attendance or
 * the active organisation changed on another device, or a notification arrived.
 * The stream starts with a snapshot.
 *
 * It ends when the server stops (a deploy) or the connection breaks, and is
 * opened again here. Events of the gap are lost: a stream that comes back
 * reloads the page data. Returns the unsubscribe function.
 */
export function connectLive(handlers: {
	/**
	 * Attendance, the active organisation or entries changed elsewhere (an
	 * agent over MCP, specs/013): reload the page data.
	 */
	onReload: () => void;
	onNotification: () => void;
	/** Another device booked time (stop, switch, undo): entries and the day changed (R14). */
	onBooked?: () => void;
}): () => void {
	const stop = new AbortController();
	let wasOpen = false;

	/** `first`: the snapshot a connection starts with. */
	function handle(event: LiveEvent, first: boolean) {
		if (event.type === 'notification') return handlers.onNotification();
		if (event.type === 'reload') return handlers.onReload();
		const before = _timer;
		const reopened = first && wasOpen;
		// Another timer may run since the gap, its version starts at 1 again.
		if (reopened) _timer = null;
		wasOpen = true;
		apply(event);
		if (reopened) {
			handlers.onReload();
			handlers.onNotification();
		} else if (before && (!_timer || _timer.startedAt !== before.startedAt)) {
			handlers.onBooked?.();
		}
	}

	async function run() {
		for (let attempt = 0; !stop.signal.aborted; attempt++) {
			const openedAt = Date.now();
			try {
				let first = true;
				for await (const event of liveEvents(stop.signal)) {
					handle(event, first);
					first = false;
				}
			} catch (err) {
				if (stop.signal.aborted) return;
				// The session ended (signed out elsewhere, new password, locked
				// account): the reload leads to the sign-in page.
				if (ConnectError.from(err).code === Code.Unauthenticated) return handlers.onReload();
			}
			if (Date.now() - openedAt > STABLE_MS) attempt = 0;
			await new Promise((done) => setTimeout(done, reconnectDelay(attempt)));
		}
	}

	void run();
	return () => stop.abort();
}
