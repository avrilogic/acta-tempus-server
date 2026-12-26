import * as v from 'valibot';

/** /admin/settings (docu/feat/collaboration P2–P5). */
export const PlatformSettingsSchema = v.object({
	registration: v.picklist(['open', 'invite']),
	uploadsEnabled: v.boolean(),
	uploadMaxMb: v.pipe(
		v.number('validation.numberRequired'),
		v.integer(),
		v.minValue(1, 'validation.uploadMaxRange'),
		v.maxValue(100, 'validation.uploadMaxRange')
	),
	/** 0: unlimited. */
	orgQuotaMb: v.pipe(
		v.number('validation.numberRequired'),
		v.integer(),
		v.minValue(0, 'validation.quotaRange'),
		v.maxValue(1_000_000, 'validation.quotaRange')
	),
	/** People per organisation (specs/023); 0: unlimited. */
	orgSeats: v.pipe(
		v.number('validation.numberRequired'),
		v.integer(),
		v.minValue(0, 'validation.seatsRange'),
		v.maxValue(100_000, 'validation.seatsRange')
	),
	/** specs/013 FR-011 */
	mcpEnabled: v.boolean(),
	/** specs/014 FR-010 */
	agentReportsEnabled: v.boolean(),
	/** specs/014 FR-041 */
	personReportsEnabled: v.boolean()
});

export type PlatformSettings = v.InferOutput<typeof PlatformSettingsSchema>;

/** /admin/organizations/<id>; empty: the platform's number counts. */
export const OrgSeatsSchema = v.object({
	seats: v.pipe(v.string(), v.trim(), v.regex(/^(\d{1,5}|100000)?$/, 'validation.seatsRange'))
});

/** /admin/organizations → make or rename one; without a slug it comes from the name. */
export const AdminOrgSchema = v.object({
	name: v.pipe(v.string(), v.trim(), v.minLength(1, 'validation.nameRequired')),
	slug: v.pipe(v.string(), v.trim())
});
