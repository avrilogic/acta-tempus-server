/**
 * Notification kinds (docu/feat/collaboration N3). The backend stores `type` +
 * `data`; the text is written here with `i18n.t('notify.<type>.title' |
 * '.body', data)` in the reader's language.
 */
export type NotificationType =
	| 'invite.received'
	| 'invite.accepted'
	| 'invite.declined'
	| 'member.joined'
	| 'membership.role'
	| 'membership.removed'
	| 'entry.changedByAdmin'
	| 'entry.deletedByAdmin'
	| 'budget.threshold'
	| 'reminder.timer'
	| 'reminder.attendance'
	| 'reminder.missingTime'
	| 'reminder.carryover'
	| 'leave.negativeBalance'
	| 'leave.memberNegativeBalance'
	| 'leave.requested'
	| 'leave.decided'
	| 'leave.withdrawn'
	| 'agentReport.received'
	| 'agentReport.reopened'
	| 'agentReport.reply'
	| 'agentReport.status';

export type NotificationItem = {
	id: string;
	type: NotificationType;
	data: Record<string, string | number>;
	link: string | null;
	orgId: string | null;
	orgName: string | null;
	readAt: number | null;
	createdAt: number;
};

/** What reaches the account (N4): one switch per kind. */
export type NotificationPrefs = {
	team: boolean;
	entries: boolean;
	budget: boolean;
	leave: boolean;
	reminderTimer: boolean;
	reminderAttendance: boolean;
	reminderMissingTime: boolean;
	/** After how many hours a running stopwatch is worth a reminder, 1 to 24. */
	timerHours: number;
};
