import { loadNotificationPrefs } from '#lib/calls/notifications.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async () => ({ prefs: await loadNotificationPrefs() });
