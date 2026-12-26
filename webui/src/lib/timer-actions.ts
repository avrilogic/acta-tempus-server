import { toast } from 'svelte-sonner';
import { errorMessage } from '#lib/api.js';
import { refreshAll } from '#lib/refresh.svelte.js';
import { i18n } from '#lib/i18n/index.js';
import { stopwatch } from '#lib/stopwatch.svelte.js';
import { formatHM } from '#lib/utils.js';

/**
 * What the header clock does beyond start, pause and stop (specs/012): switch
 * to the next task without a gap, with an undo, and start where the last
 * entry ended.
 */

/** Long enough to read the notice and reach "Undo" (as in entry-actions.ts). */
export const UNDO_MS = 10_000;

/**
 * Books the running task up to now and starts `projectId` at the same
 * instant (R1). Shows what was booked with "Rückgängig" (R3). Resolves to
 * true when the timer runs on the new project.
 */
export async function switchTask(
	projectId: string,
	nameOf: (projectId: string) => string,
	details: { activityId?: string | null; description?: string; billable?: boolean | null } = {}
): Promise<boolean> {
	if (stopwatch.state === 'idle') return false;
	if (stopwatch.projectId === projectId && Object.keys(details).length === 0) return true;
	const result = await stopwatch.switchTo(projectId, details);
	if (!result) return false;
	if (result.entries.length === 0) return true;
	await refreshAll();
	const sec = result.entries.reduce((s, e) => s + e.durationSec, 0);
	toast.success(
		i18n.t('timer.switch.done', {
			project: nameOf(projectId),
			previous: nameOf(result.previous.projectId),
			duration: formatHM(sec)
		}),
		{
			duration: UNDO_MS,
			action: {
				label: i18n.t('entryMenu.undo'),
				onClick: async () => {
					try {
						await stopwatch.undoSwitch();
						await refreshAll();
						toast.success(i18n.t('entryMenu.undone'));
					} catch (err) {
						toast.error(errorMessage(err, i18n.t('timer.switch.undoGone')));
					}
				}
			}
		}
	);
	return true;
}

/** Starts the timer at the end of the last entry, to the millisecond (FR-006). */
export function startFromLastEnd(projectId: string, end: number): Promise<boolean> {
	return stopwatch.start(projectId, { startedAt: end });
}
