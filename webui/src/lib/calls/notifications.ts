import { notifications } from '#lib/api.js';
import type {
	Notification as PbNotification,
	NotificationPrefs as PbPrefs
} from '#lib/gen/acta/accounts/v1/notifications_pb.js';
import type { NotificationItem, NotificationPrefs, NotificationType } from '#lib/notifications.js';
import { instant, ms, msOrNull } from './wire.js';

function toItem(n: PbNotification): NotificationItem {
	return {
		id: n.id,
		type: n.type as NotificationType,
		data: (n.data ?? {}) as NotificationItem['data'],
		link: n.link ?? null,
		orgId: n.orgId ?? null,
		orgName: n.orgName ?? null,
		readAt: msOrNull(n.readAt),
		createdAt: ms(n.createdAt)
	};
}

/** The newest first; `before`: only older ones. */
export async function listNotifications(ask: {
	unreadOnly?: boolean;
	before?: number;
	limit: number;
}): Promise<NotificationItem[]> {
	const res = await notifications.list({
		...ask,
		before: ask.before === undefined ? undefined : instant(ask.before)
	});
	return res.notifications.map(toItem);
}

export async function countUnread(): Promise<number> {
	return (await notifications.unreadCount({})).count;
}

export async function markNotificationsRead(ids: string[]): Promise<void> {
	await notifications.markRead({ ids });
}

export async function markAllNotificationsRead(): Promise<void> {
	await notifications.markAllRead({});
}

export async function deleteNotification(id: string): Promise<void> {
	await notifications.delete({ id });
}

/** The contract names what is switched off, the page has a switch for what is on. */
const SWITCHES = {
	team: 'team',
	entries: 'entries',
	budget: 'budget',
	leave: 'leave',
	reminderTimer: 'reminder.timer',
	reminderAttendance: 'reminder.attendance',
	reminderMissingTime: 'reminder.missingTime'
} as const satisfies Record<Exclude<keyof NotificationPrefs, 'timerHours'>, string>;

function toPrefs({ disabled, timerHours }: PbPrefs): NotificationPrefs {
	const on = (key: keyof typeof SWITCHES) => !disabled.includes(SWITCHES[key]);
	return {
		team: on('team'),
		entries: on('entries'),
		budget: on('budget'),
		leave: on('leave'),
		reminderTimer: on('reminderTimer'),
		reminderAttendance: on('reminderAttendance'),
		reminderMissingTime: on('reminderMissingTime'),
		timerHours
	};
}

export async function loadNotificationPrefs(): Promise<NotificationPrefs> {
	return toPrefs((await notifications.preferences({})).preferences!);
}

export async function saveNotificationPrefs(prefs: NotificationPrefs): Promise<void> {
	const keys = Object.keys(SWITCHES) as (keyof typeof SWITCHES)[];
	const disabled = keys.filter((key) => !prefs[key]).map((key) => SWITCHES[key]);
	await notifications.setPreferences({ preferences: { disabled, timerHours: prefs.timerHours } });
}
