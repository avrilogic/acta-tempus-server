import type { SaveModalData, TimeEntry } from './types.js';
import type { LeaveRow } from './leave/requests.js';

/** Opens the timer dialog: start a timer (also in the past) or edit the running one (specs/008). */
export type TimerDialogRequest = {
	/** `switch`: book the running task now and start the next one (specs/012). */
	mode: 'start' | 'edit' | 'switch';
	startedAt?: number;
	projectId?: string | null;
	activityId?: string | null;
	description?: string;
	billable?: boolean | null;
};

/** Opens the leave dialog (specs/010 US3): a new range, or an existing leave to edit. */
export type LeaveDialogRequest = {
	from: string;
	to: string;
	halfStart?: boolean;
	halfEnd?: boolean;
	/** The leave being edited. */
	leave?: LeaveRow;
};

class AppState {
	saveModal = $state<SaveModalData | null>(null);
	/** Entry whose attachments are shown in the side sheet. */
	docsEntry = $state<TimeEntry | null>(null);
	timerDialog = $state<TimerDialogRequest | null>(null);
	/** Entry whose new day is being picked (entry menu "pick a date…", specs/009). */
	moveEntry = $state<TimeEntry | null>(null);
	leaveDialog = $state<LeaveDialogRequest | null>(null);
}

export const appstate = new AppState();

export function openLeaveDialog(request: LeaveDialogRequest) {
	appstate.leaveDialog = request;
}
