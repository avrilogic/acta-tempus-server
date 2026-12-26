import { describe, expect, test } from 'vitest';
import { safeRedirect } from '#lib/safe-redirect.js';

/**
 * Where the login may send people (`redirectTo`), against the pure module,
 * without a browser. Run alone with `E2E_BASE_URL=http://localhost:1` so no
 * server starts.
 */

describe('safeRedirect', () => {
	for (const path of ['/', '/time', '/join/abc123', '/reports?from=2026-12-01&to=2026-12-31#sum']) {
		test(`keeps ${path}`, () => {
			expect(safeRedirect(path)).toBe(path);
		});
	}

	// Browsers drop tabs and line breaks from an address and read \ as /, so
	// each of these would open https://evil.test/.
	for (const value of [
		'/\t/evil.test',
		'/\n/evil.test',
		'/\r/evil.test',
		'\t//evil.test',
		'/\\evil.test',
		'/\t\\evil.test',
		'\\\\evil.test',
		'//evil.test',
		'https://evil.test'
	]) {
		test(`refuses ${JSON.stringify(value)}`, () => {
			expect(safeRedirect(value)).toBeNull();
		});
	}

	test('refuses every other control character, an empty and a missing value', () => {
		for (const code of [...Array(0x20).keys(), 0x7f]) {
			expect(
				safeRedirect(`/time${String.fromCharCode(code)}`),
				`0x${code.toString(16)}`
			).toBeNull();
		}
		expect(safeRedirect('')).toBeNull();
		expect(safeRedirect(null)).toBeNull();
		expect(safeRedirect(undefined)).toBeNull();
	});
});
