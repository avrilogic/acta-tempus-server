import type { Timestamp } from '@bufbuild/protobuf/wkt';
import { live, timer } from '#lib/api.js';
import {
	LiveEventType,
	RunState,
	type TimerState as PbTimer
} from '#lib/gen/acta/entries/v1/timer_pb.js';
import type { TimeEntry, TimerState } from '#lib/types.js';
import { toEntry } from './entries.js';
import { instant, ms, msOrNull, word } from './wire.js';

/** The timer as the server has it; its clock corrects a wrong one here. */
export type Snapshot = { timer: TimerState | null; serverNow: number };

export interface TimerDetails {
	projectId?: string;
	/** `null`: none. */
	activityId?: string | null;
	description?: string;
	/** `null`: the project's default when it stops. */
	billable?: boolean | null;
	startedAt?: number;
}

function toTimer(t: PbTimer): TimerState {
	return {
		state: word(RunState, t.state) ?? 'running',
		projectId: t.projectId,
		activityId: t.activityId ?? null,
		description: t.description,
		billable: t.billable ?? null,
		startedAt: ms(t.startedAt),
		segmentStartedAt: msOrNull(t.segmentStartedAt),
		accumulatedMs: t.accumulatedMs,
		version: t.version
	};
}

const snapshot = (res: { timer?: PbTimer; serverNow?: Timestamp }): Snapshot => ({
	timer: res.timer ? toTimer(res.timer) : null,
	serverNow: ms(res.serverNow)
});

/** For a new timer: what is `null` is left out. */
const fresh = (d: TimerDetails) => ({
	activityId: d.activityId ?? undefined,
	description: d.description,
	billable: d.billable ?? undefined
});

export const getTimer = async () => snapshot(await timer.get({}));
export const pauseTimer = async (version: number) => snapshot(await timer.pause({ version }));
export const resumeTimer = async (version: number) => snapshot(await timer.resume({ version }));
export const undoSwitch = async (version: number) => snapshot(await timer.undoSwitch({ version }));

export async function startTimer(projectId: string, details: TimerDetails): Promise<Snapshot> {
	const startedAt = details.startedAt === undefined ? undefined : instant(details.startedAt);
	return snapshot(await timer.start({ ...fresh(details), projectId, startedAt }));
}

/** Changes what is given. */
export async function updateTimer(version: number, details: TimerDetails): Promise<Snapshot> {
	return snapshot(
		await timer.update({
			version,
			projectId: details.projectId,
			activityId: details.activityId === null ? '' : details.activityId,
			description: details.description,
			billable: details.billable ?? undefined,
			clearBillable: details.billable === null,
			startedAt: details.startedAt === undefined ? undefined : instant(details.startedAt)
		})
	);
}

/** Books one entry per run segment (specs/012 R2), by start. */
export async function stopTimer(
	version: number
): Promise<{ entries: TimeEntry[]; serverNow: number }> {
	const res = await timer.stop({ version });
	return { entries: res.entries.map(toEntry), serverNow: ms(res.serverNow) };
}

/** Books what ran and goes on with `projectId` from the same instant. */
export async function switchTimer(
	version: number,
	projectId: string,
	details: TimerDetails
): Promise<Snapshot & { entries: TimeEntry[] }> {
	const res = await timer.switch({ ...fresh(details), version, projectId });
	return { ...snapshot(res), entries: res.entries.map(toEntry) };
}

export type LiveEvent =
	| ({ type: 'timer' } & Snapshot)
	| { type: 'notification' }
	/** Attendance, the active organisation, entries or master data changed. */
	| { type: 'reload' };

/** What changes elsewhere while the page is open; starts with the timer as it is. */
export async function* liveEvents(signal: AbortSignal): AsyncGenerator<LiveEvent> {
	for await (const event of live.events({}, { signal })) {
		if (event.type === LiveEventType.TIMER) yield { type: 'timer', ...snapshot(event) };
		else if (event.type === LiveEventType.NOTIFICATION) yield { type: 'notification' };
		else if (event.type !== LiveEventType.KEEP_ALIVE) yield { type: 'reload' };
	}
}
