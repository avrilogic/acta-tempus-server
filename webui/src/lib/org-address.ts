/**
 * The address of an organisation, for its people to sign in (specs/020):
 * `<slug>.<host>` where the app is at `app.<host>`, otherwise a path of the app.
 */
export function orgAddress(
	slug: string,
	ownHosts: boolean,
	at: Pick<URL, 'protocol' | 'host' | 'origin'>
): string {
	return ownHosts
		? `${at.protocol}//${slug}.${at.host.replace(/^app\./, '')}`
		: `${at.origin}/enter/${slug}`;
}
