/**
 * Notification kinds (docu/feat/collaboration N3). The backend stores `type` +
 * `data`; the text is written here with `i18n.t('notify.<type>.title' |
 * '.body', data)` in the reader's language.
 */
export type NotificationType =
	| 'account.password'
	| 'account.connected'
	| 'account.disconnected'
	| 'account.key'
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

/** What news is about, as people choose for it (N4, specs/027). */
export type NewsKind = Switched | 'invites' | 'reports';
type Switched = Exclude<keyof Switches, 'timerHours'>;

/** When a mail comes; `daily`: with everything else of the day. */
export type MailWay = 'atOnce' | 'daily' | 'never';
/** A choice for all kinds at once; `quiet`: at once only what cannot wait. */
export type MailPreset = 'quiet' | 'all' | 'own';

/** Where mails go, and when they come with `quiet`. */
export type NewsMail = {
	address: string;
	/** Without that nothing goes there. */
	confirmed: boolean;
	quiet: Record<NewsKind, MailWay>;
};

/** What reaches the account (N4), and when its mail comes: `teamMail` and so on. */
export type NotificationPrefs = Switches & { mailPreset: MailPreset } & {
	[K in NewsKind as `${K}Mail`]: MailWay;
};

/** One switch per kind that need not be in the list. */
type Switches = {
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
