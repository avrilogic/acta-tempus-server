import { toast } from 'svelte-sonner';
import { errorMessage } from '#lib/api.js';
import { createEntry, deleteEntry as removeEntry, updateEntry } from '#lib/calls/entries.js';
import { refreshAll } from '#lib/refresh.svelte.js';
import { i18n } from '#lib/i18n/index.js';
import { stopwatch } from '#lib/stopwatch.svelte.js';
import { confirmDialog } from '#lib/confirm.svelte.js';
import type { TimeEntry } from '#lib/types.js';

/**
 * What the entry menus and the calendar do to an entry (specs/009). Every
 * change goes through lib/calls/entries.ts like the dialog does — same permissions,
 * same notifications — and offers an undo where one is possible.
 */

export type EntryLike = Pick<
	TimeEntry,
	'id' | 'projectId' | 'activityId' | 'startedAt' | 'durationSec' | 'description' | 'billable'
>;

function failed(err: unknown) {
	toast.error(errorMessage(err, i18n.t('entryMenu.failed')));
}

/** Long enough to read the notice and reach "Undo" (the default is 4 s). */
const UNDO_MS = 10_000;

function undoAction(run: () => Promise<unknown>) {
	return {
		label: i18n.t('entryMenu.undo'),
		onClick: async () => {
			try {
				await run();
				await refreshAll();
				toast.success(i18n.t('entryMenu.undone'));
			} catch (err) {
				failed(err);
			}
		}
	};
}

/** Moves the start (and with it the day); keeps the duration. Resolves to true on success. */
export async function moveEntry(entry: EntryLike, startedAt: number): Promise<boolean> {
	if (startedAt === entry.startedAt) return true;
	const previous = entry.startedAt;
	try {
		await updateEntry(entry.id, { startedAt });
	} catch (err) {
		failed(err);
		return false;
	}
	await refreshAll();
	toast.success(i18n.t('entryMenu.moved', { date: i18n.formatDate(new Date(startedAt)) }), {
		duration: UNDO_MS,
		action: undoAction(() => updateEntry(entry.id, { startedAt: previous }))
	});
	return true;
}

/** A copy right after the original: same fields, start = end of the original. */
export async function duplicateEntry(entry: EntryLike): Promise<void> {
	try {
		const id = await createEntry({
			projectId: entry.projectId,
			activityId: entry.activityId,
			startedAt: entry.startedAt + entry.durationSec * 1000,
			durationSec: entry.durationSec,
			description: entry.description,
			billable: entry.billable
		});
		await refreshAll();
		toast.success(i18n.t('entryMenu.duplicated'), {
			duration: UNDO_MS,
			action: undoAction(() => removeEntry(id))
		});
	} catch (err) {
		failed(err);
	}
}

export async function setBillable(entry: EntryLike, billable: boolean): Promise<void> {
	try {
		await updateEntry(entry.id, { billable });
		await refreshAll();
		toast.success(i18n.t('entryMenu.updated'), {
			duration: UNDO_MS,
			action: undoAction(() => updateEntry(entry.id, { billable: !billable }))
		});
	} catch (err) {
		failed(err);
	}
}

/** Starts the timer on the entry's project, activity and description. */
export function continueEntry(entry: EntryLike) {
	return stopwatch.start(entry.projectId, {
		activityId: entry.activityId,
		description: entry.description,
		billable: entry.billable
	});
}

/** Deletes after asking; a deleted booking cannot be restored. */
export async function deleteEntry(entry: EntryLike): Promise<void> {
	const ok = await confirmDialog({
		title: i18n.t('entry.confirm.delete'),
		description: i18n.t('entry.confirm.deleteBody'),
		destructive: true
	});
	if (!ok) return;
	try {
		await removeEntry(entry.id);
		await refreshAll();
	} catch (err) {
		failed(err);
	}
}
