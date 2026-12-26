/**
 * What the dialogs check before the backend does (backend/crates/rules has the
 * rules themselves, for people and agents alike; specs/015).
 */
export const LIMITS = {
	name: 200,
	title: 200,
	activityName: 100,
	shortName: 10,
	city: 100,
	description: 5_000,
	budgetHours: 1_000_000
} as const;

export const PROJECT_STATUSES = ['active', 'paused', 'internal', 'done'] as const;

export const COLOR_PATTERN = /^#[0-9A-Fa-f]{6}$/;
