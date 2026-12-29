import { i18n } from '#lib/i18n/index.js';
import { formatDays } from '#lib/leave/format.js';
import type { NotificationItem, NotificationType } from '#lib/notifications.js';

/**
 * Title and body of a notification in the reader's language (plan E7). Some
 * parameters are codes that need their own translation first.
 */
export function notificationText(item: Pick<NotificationItem, 'type' | 'data'>): {
	title: string;
	body: string;
} {
	const data: Record<string, string | number> = { ...item.data };
	if (typeof data.role === 'string') data.role = i18n.t(`role.${data.role}`);
	for (const key of ['date', 'from', 'to'] as const) {
		if (typeof data[key] === 'number') data[key] = i18n.formatDate(new Date(data[key] as number));
	}
	if (typeof data.hours === 'number') data.hours = String(data.hours);
	// Leave days in the reader's notation: 2,5 / 2.5.
	if (typeof data.days === 'number') data.days = formatDays(data.days, i18n.locale);
	const base = `notify.${item.type}`;
	let bodyKey = `${base}.body`;
	if (item.type === 'member.joined' && data.via === 'link') bodyKey = `${base}.bodyLink`;
	if (item.type === 'member.joined' && data.via === 'provider') bodyKey = `${base}.bodyProvider`;
	if (item.type === 'membership.removed' && data.self) bodyKey = `${base}.bodySelf`;
	if (item.type === 'budget.threshold' && Number(data.percent) >= 100) bodyKey = `${base}.bodyOver`;
	let titleKey = `${base}.title`;
	// specs/016: a status in the reader's language, the developers' message when there is one.
	if (item.type === 'agentReport.status') {
		if (typeof data.status === 'string') data.status = i18n.t(`agentReports.status.${data.status}`);
		if (!data.text) bodyKey = `${base}.bodyNoText`;
	}
	// The provider of an organisation opens nothing else.
	if (item.type === 'account.connected' && data.org) titleKey = `${base}.titleOrg`;
	if (item.type === 'leave.decided' && !data.approved) {
		titleKey = `${base}.titleDeclined`;
		bodyKey = data.note ? `${base}.bodyDeclinedNote` : `${base}.bodyDeclined`;
	}
	return { title: i18n.t(titleKey, data), body: i18n.t(bodyKey, data) };
}

export type NotificationTone = 'account' | 'team' | 'entries' | 'budget' | 'reminder';

export function notificationTone(type: NotificationType): NotificationTone {
	if (type.startsWith('account.')) return 'account';
	if (type.startsWith('reminder.')) return 'reminder';
	if (type.startsWith('entry.')) return 'entries';
	if (type.startsWith('budget.')) return 'budget';
	return 'team';
}

/** "vor 5 Minuten" / "5 minutes ago". */
export function timeAgo(ms: number, now = Date.now()): string {
	const rtf = new Intl.RelativeTimeFormat(i18n.locale, { numeric: 'auto' });
	const sec = Math.round((ms - now) / 1000);
	const abs = Math.abs(sec);
	if (abs < 60) return rtf.format(sec, 'second');
	if (abs < 3600) return rtf.format(Math.round(sec / 60), 'minute');
	if (abs < 86400) return rtf.format(Math.round(sec / 3600), 'hour');
	if (abs < 7 * 86400) return rtf.format(Math.round(sec / 86400), 'day');
	return i18n.formatDate(new Date(ms));
}
