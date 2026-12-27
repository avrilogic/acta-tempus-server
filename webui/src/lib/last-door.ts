/**
 * The organisation whose provider opened the last session in this browser:
 * whoever is signed out goes back to its door and not to a sign-in with a
 * password they may not have (specs/020).
 */
const KEY = 'acta:door';

export function lastDoor(): string | null {
	try {
		return localStorage.getItem(KEY);
	} catch {
		return null; // no storage: the usual sign-in
	}
}

export function rememberDoor(slug: string | null): void {
	try {
		if (slug) localStorage.setItem(KEY, slug);
		else localStorage.removeItem(KEY);
	} catch {
		// no storage
	}
}
