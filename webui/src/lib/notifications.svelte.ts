import { goto } from '$app/navigation';
import {
	countUnread,
	deleteNotification,
	listNotifications,
	markAllNotificationsRead,
	markNotificationsRead
} from '#lib/calls/notifications.js';
import type { NotificationItem } from '#lib/notifications.js';
import { notificationText } from '#lib/notification-text.js';

const DESKTOP_KEY = 'acta:desktop-notifications';

/**
 * Client state of the notification bell (docu/feat/collaboration N1, N2).
 * The live subscription calls `refresh()` when a notification arrives.
 */
class NotificationCenter {
	unread = $state(0);
	items = $state<NotificationItem[]>([]);
	loaded = $state(false);
	loading = $state(false);

	setUnread(n: number) {
		this.unread = n;
	}

	async load() {
		this.loading = true;
		try {
			this.items = await listNotifications({ limit: 15 });
			this.loaded = true;
		} finally {
			this.loading = false;
		}
	}

	/** After a live event: new count, the list if it was shown, a desktop hint. */
	async refresh() {
		const before = this.unread;
		this.unread = await countUnread();
		if (this.loaded || this.unread > before) await this.load();
		if (this.unread > before) this.showDesktop();
	}

	async markRead(ids: string[]) {
		const now = Date.now();
		this.items = this.items.map((n) =>
			ids.includes(n.id) && !n.readAt ? { ...n, readAt: now } : n
		);
		await markNotificationsRead(ids);
		this.unread = await countUnread();
	}

	async markAllRead() {
		const now = Date.now();
		this.items = this.items.map((n) => (n.readAt ? n : { ...n, readAt: now }));
		this.unread = 0;
		await markAllNotificationsRead();
	}

	async remove(id: string) {
		this.items = this.items.filter((n) => n.id !== id);
		await deleteNotification(id);
		this.unread = await countUnread();
	}

	/** Browser notification while the tab is in the background (opt-in per device). */
	private showDesktop() {
		if (typeof document === 'undefined' || !document.hidden || !desktopNotifications.enabled)
			return;
		const latest = this.items.find((n) => !n.readAt);
		if (!latest || typeof Notification === 'undefined') return;
		const { title, body } = notificationText(latest);
		const shown = new Notification(title, { body, icon: '/favicon.svg', tag: latest.id });
		shown.onclick = () => {
			window.focus();
			// eslint-disable-next-line svelte/no-navigation-without-resolve -- stored internal path
			if (latest.link) goto(latest.link);
		};
	}
}

export const notificationCenter = new NotificationCenter();

/** Desktop notifications are a per-browser choice, hence localStorage. */
export const desktopNotifications = {
	get supported() {
		return typeof Notification !== 'undefined';
	},
	get enabled() {
		try {
			return (
				localStorage.getItem(DESKTOP_KEY) === '1' &&
				typeof Notification !== 'undefined' &&
				Notification.permission === 'granted'
			);
		} catch {
			return false;
		}
	},
	async enable(): Promise<boolean> {
		if (typeof Notification === 'undefined') return false;
		const permission = await Notification.requestPermission();
		try {
			localStorage.setItem(DESKTOP_KEY, permission === 'granted' ? '1' : '0');
		} catch {
			// private mode: the choice lasts for this page only
		}
		return permission === 'granted';
	},
	disable() {
		try {
			localStorage.setItem(DESKTOP_KEY, '0');
		} catch {
			// nothing to persist
		}
	}
};
