import { expect, test } from 'vitest';
import { startsEmploymentMidYear, statutoryMinimum } from '#lib/leave/entitlement.js';

test('statutory minimum: 24 days on six, 20 on five, 16 on four working days', () => {
	expect(statutoryMinimum(6)).toBe(24);
	expect(statutoryMinimum(5)).toBe(20);
	expect(statutoryMinimum(4)).toBe(16);
});

test('a previous employer is asked for only where an employment starts inside a year (§ 6)', () => {
	const row = (validFrom: string, weeklyHours = 40, employer = '') => ({
		validFrom,
		weeklyHours,
		employer
	});
	const first = row('2026-04-01');
	expect(startsEmploymentMidYear([first], first)).toBe(true);
	const newYear = row('2026-01-01');
	expect(startsEmploymentMidYear([newYear], newYear)).toBe(false);
	const more = row('2026-08-01', 32);
	expect(startsEmploymentMidYear([first, more], more)).toBe(false);
	const other = row('2026-08-01', 40, 'Neue GmbH');
	expect(startsEmploymentMidYear([first, other], other)).toBe(true);
	const left = row('2026-06-01', 0);
	expect(startsEmploymentMidYear([first, left], left)).toBe(false);
	expect(startsEmploymentMidYear([first, left, more], more)).toBe(true);
});
