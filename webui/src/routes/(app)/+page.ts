import { listEntries, summarize } from '#lib/calls/entries.js';
import { getMonday, localDateKey } from '#lib/utils.js';
import type { PageLoad } from './$types';

/** How far back "booked last" reaches. */
const RECENT_DAYS = 90;
const RECENT_PROJECTS = 4;

export const load: PageLoad = async () => {
	const today = new Date();
	const day = (n: number) => new Date(today.getFullYear(), today.getMonth(), today.getDate() + n);
	const monday = getMonday(today);
	const nextMonday = new Date(monday.getFullYear(), monday.getMonth(), monday.getDate() + 7);
	const month = new Date(today.getFullYear(), today.getMonth(), 1);
	const nextMonth = new Date(today.getFullYear(), today.getMonth() + 1, 1);

	const [entries, byDay, byProject] = await Promise.all([
		listEntries(day(0), day(1)),
		summarize({ by: ['day'], mine: true, from: Math.min(+monday, +month) }),
		summarize({ by: ['project'], mine: true, from: day(-RECENT_DAYS) })
	]);

	/** Seconds booked on the days in [from, to). */
	const booked = (from: Date, to: Date) => {
		const [first, end] = [localDateKey(from), localDateKey(to)];
		return byDay.rows
			.filter((r) => r.day !== null && r.day >= first && r.day < end)
			.reduce((sum, r) => sum + r.durationSec, 0);
	};

	return {
		today,
		/** The own entries of today, the latest first. */
		entries: entries.reverse(),
		weekSec: booked(monday, nextMonday),
		monthSec: booked(month, nextMonth),
		/** Ids of the projects booked last, the latest first. */
		recentProjects: byProject.rows
			.sort((a, b) => (b.lastStartedAt ?? 0) - (a.lastStartedAt ?? 0))
			.slice(0, RECENT_PROJECTS)
			.map((r) => r.projectId ?? '')
	};
};
