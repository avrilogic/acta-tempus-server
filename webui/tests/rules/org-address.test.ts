import { describe, expect, it } from 'vitest';
import { orgAddress, slugFrom } from '#lib/org-address.js';

describe('the address of an organisation', () => {
	it('is a host of its own next to app.', () => {
		const at = new URL('https://app.acta.example/settings');
		expect(orgAddress('nordlicht', true, at)).toBe('https://nordlicht.acta.example');
		const port = new URL('http://app.start.localhost:4173/');
		expect(orgAddress('nordlicht', true, port)).toBe('http://nordlicht.start.localhost:4173');
	});

	it('is a path where the app has one address', () => {
		const at = new URL('https://time.company.example/settings');
		expect(orgAddress('nordlicht', false, at)).toBe('https://time.company.example/enter/nordlicht');
	});

	it('is found in what somebody types', () => {
		expect(slugFrom(' Nordlicht ')).toBe('nordlicht');
		expect(slugFrom('https://nordlicht.acta.example/')).toBe('nordlicht');
		expect(slugFrom('time.company.example/enter/nordlicht?to=/time')).toBe('nordlicht');
		expect(slugFrom('')).toBe('');
	});
});
