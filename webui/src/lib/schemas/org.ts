import * as v from 'valibot';

const HEX = /^#[0-9A-Fa-f]{6}$/;

/** /settings → General (docu/feat/collaboration S1). */
export const OrgGeneralSchema = v.object({
	name: v.pipe(v.string(), v.trim(), v.minLength(1, 'validation.nameRequired'), v.maxLength(80)),
	slug: v.pipe(
		v.string(),
		v.trim(),
		v.toLowerCase(),
		v.regex(/^[a-z0-9][a-z0-9-]{0,46}[a-z0-9]$/, 'validation.slugInvalid')
	),
	defaultLocale: v.picklist(['de', 'en']),
	screenshotsEnabled: v.boolean()
});

/** /settings → General → branding colours. */
export const OrgBrandingSchema = v.object({
	primaryColor: v.pipe(v.string(), v.trim(), v.regex(HEX, 'validation.hexColor')),
	secondaryColor: v.pipe(v.string(), v.trim(), v.regex(HEX, 'validation.hexColor'))
});

/** /settings → Agent-Zugriff (specs/013 R19): team organisations only. */
export const OrgAgentSchema = v.object({
	agentAccess: v.boolean(),
	agentWriteWindowMax: v.pipe(v.number(), v.integer(), v.minValue(0), v.maxValue(90))
});
