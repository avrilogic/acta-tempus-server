/**
 * A `redirectTo` value if it is a path of this app — never another origin (open redirect).
 *
 * Browsers drop tabs and line breaks from an address and read `\` as `/`, so
 * `/<tab>/other.site` would leave the app too: no control character and no
 * backslash gets through.
 */
export function safeRedirect(value: string | null | undefined): string | null {
	if (!value || /[\p{Cc}\\]/u.test(value) || !value.startsWith('/') || value.startsWith('//')) {
		return null;
	}
	return value;
}
