type At = Pick<URL, 'protocol' | 'host' | 'origin'>;

/**
 * What stands around the slug in the address of an organisation (specs/020):
 * `<slug>.<host>` where the app is at `app.<host>`, otherwise a path of the app.
 */
export function aroundSlug(ownHosts: boolean, at: Pick<At, 'host'>) {
	return ownHosts
		? { before: '', after: `.${at.host.replace(/^app\./, '')}` }
		: { before: `${at.host}/enter/`, after: '' };
}

/** The address of an organisation, for its people to sign in. */
export function orgAddress(slug: string, ownHosts: boolean, at: At): string {
	const { before, after } = aroundSlug(ownHosts, at);
	return `${at.protocol}//${before}${slug}${after}`;
}

/** The slug in what somebody typed or pasted: the slug alone or a whole address. */
export function slugFrom(typed: string): string {
	const address = typed
		.trim()
		.toLowerCase()
		.replace(/^https?:\/\//, '');
	const [, path] = address.split('/enter/');
	return (path ?? address).split(/[./?#]/)[0];
}
