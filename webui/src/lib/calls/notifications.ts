import { notifications } from '#lib/api.js';
import {
	MailPreset as PbPreset,
	MailWay as PbWay,
	type Notification as PbNotification,
	type NotificationPrefs as PbPrefs
} from '#lib/gen/acta/accounts/v1/notifications_pb.js';
import type {
	MailPreset,
	MailWay,
	NewsKind,
	NewsMail,
	NotificationItem,
	NotificationPrefs,
	NotificationType
} from '#lib/notifications.js';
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
} as const;
const KINDS: Record<NewsKind, string> = { ...SWITCHES, invites: 'invites', reports: 'reports' };
const kinds = Object.keys(KINDS) as NewsKind[];

const WAYS: Record<MailWay, PbWay> = {
	atOnce: PbWay.AT_ONCE,
	daily: PbWay.DAILY,
	never: PbWay.NEVER
};
const PRESETS: Record<MailPreset, PbPreset> = {
	quiet: PbPreset.QUIET,
	all: PbPreset.ALL,
	own: PbPreset.OWN
};

const nameOf = <T extends string, N>(names: Record<T, N>, value: N | undefined, other: T) =>
	(Object.keys(names) as T[]).find((name) => names[name] === value) ?? other;

type Ways = { [K in NewsKind as `${K}Mail`]: MailWay };

function toPrefs({ disabled, timerHours, mailPreset, mailWays }: PbPrefs): NotificationPrefs {
	const on = (key: keyof typeof SWITCHES) => !disabled.includes(SWITCHES[key]);
	const ways = kinds.map((k) => [`${k}Mail`, nameOf(WAYS, mailWays[KINDS[k]], 'daily')]);
	return {
		team: on('team'),
		entries: on('entries'),
		budget: on('budget'),
		leave: on('leave'),
		reminderTimer: on('reminderTimer'),
		reminderAttendance: on('reminderAttendance'),
		reminderMissingTime: on('reminderMissingTime'),
		timerHours,
		mailPreset: nameOf(PRESETS, mailPreset, 'quiet'),
		...(Object.fromEntries(ways) as Ways)
	};
}

/** `mail` is null where this installation sends none. */
export async function loadNotificationPrefs(): Promise<{
	prefs: NotificationPrefs;
	mail: NewsMail | null;
}> {
	const { preferences, mail } = await notifications.preferences({});
	const quiet = kinds.map((k) => [k, nameOf(WAYS, mail?.quietWays[KINDS[k]], 'daily')]);
	return {
		prefs: toPrefs(preferences!),
		mail: mail
			? {
					address: mail.address,
					confirmed: mail.confirmed,
					quiet: Object.fromEntries(quiet) as NewsMail['quiet']
				}
			: null
	};
}

export async function saveNotificationPrefs(prefs: NotificationPrefs): Promise<void> {
	const keys = Object.keys(SWITCHES) as (keyof typeof SWITCHES)[];
	await notifications.setPreferences({
		preferences: {
			disabled: keys.filter((key) => !prefs[key]).map((key) => SWITCHES[key]),
			timerHours: prefs.timerHours,
			mailPreset: PRESETS[prefs.mailPreset],
			mailWays: Object.fromEntries(kinds.map((k) => [KINDS[k], WAYS[prefs[`${k}Mail`]]]))
		}
	});
}

/** Mails a code to the address of the account. */
export async function sendAddressCode(): Promise<void> {
	await notifications.sendAddressCode({});
}

export async function confirmAddress(code: string): Promise<void> {
	await notifications.confirmAddress({ code });
}
