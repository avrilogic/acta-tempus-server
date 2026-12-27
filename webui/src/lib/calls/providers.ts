import { providers } from '#lib/api.js';
import { Wish } from '#lib/gen/acta/accounts/v1/providers_pb.js';
import { ms } from './wire.js';

export { Wish };

/**
 * Leads the browser to a sign-in provider (specs/020); it comes back to
 * `backTo`, or to a page that says what went wrong. Without `org` it is the
 * provider of the installation.
 */
export async function goToProvider(
	wish: Wish,
	{ org = '', backTo = '/' }: { org?: string; backTo?: string } = {}
): Promise<void> {
	const { address } = await providers.begin({ orgSlug: org, wish, backTo });
	location.assign(address);
}

/** Somebody who came back and has no account here yet. */
export interface Arrival {
	provider: string;
	/** Empty: the provider is the installation's. */
	orgName: string;
	email: string;
	firstName: string;
	lastName: string;
	/** An account with this address needs no code. */
	emailConfirmed: boolean;
	backTo: string;
}

/** `null`: nobody waits, or not any more. */
export async function getArrival(): Promise<Arrival | null> {
	const { arrival } = await providers.getArrival({});
	if (!arrival) return null;
	const { provider, orgName, email, firstName, lastName, emailConfirmed, backTo } = arrival;
	return { provider, orgName, email, firstName, lastName, emailConfirmed, backTo };
}

/** Without an address: the account that is signed in. Returns where to go on. */
export async function connect(email: string, password: string): Promise<string> {
	return (await providers.connect({ email, password })).to;
}

/** A provider that opens the account, or one organisation of it. */
export interface Way {
	id: string;
	provider: string;
	orgName: string;
	connectedAt: number;
}

export interface Ways {
	ways: Way[];
	/** The provider of the installation; empty: it has none. */
	provider: string;
}

export async function listWays(): Promise<Ways> {
	const { ways, provider } = await providers.listWays({});
	return {
		provider,
		ways: ways.map((w) => ({
			id: w.id,
			provider: w.provider,
			orgName: w.orgName,
			connectedAt: ms(w.connectedAt)
		}))
	};
}

/** Ends the account's other sessions. */
export async function disconnect(id: string, password: string): Promise<void> {
	await providers.disconnect({ id, password });
}

/** The provider of the active organisation. */
export interface OrgProvider {
	label: string;
	issuer: string;
	clientId: string;
	/** Somebody has come back from it with these settings. */
	tested: boolean;
	enabled: boolean;
	required: boolean;
	updatedAt: number;
	updatedBy: string;
}

export interface OrgProviderPage {
	/** Whether the installation is set up for it. */
	available: boolean;
	/** The address the provider sends people back to. */
	redirect: string;
	provider: OrgProvider | null;
}

export async function getOrgProvider(): Promise<OrgProviderPage> {
	const { available, redirect, provider: p } = await providers.getProvider({});
	return {
		available,
		redirect,
		provider: p
			? {
					label: p.label,
					issuer: p.issuer,
					clientId: p.clientId,
					tested: p.tested,
					enabled: p.enabled,
					required: p.required,
					updatedAt: ms(p.updatedAt),
					updatedBy: p.updatedBy
				}
			: null
	};
}

/** An empty secret keeps the one that is stored. */
export async function saveOrgProvider(
	change: { label: string; issuer: string; clientId: string; clientSecret: string },
	password: string
): Promise<void> {
	await providers.saveProvider({ ...change, password });
}

export async function useOrgProvider(
	use: { enabled: boolean; required: boolean },
	password: string
): Promise<void> {
	await providers.setProviderUse({ ...use, password });
}

export async function removeOrgProvider(password: string): Promise<void> {
	await providers.removeProvider({ password });
}

/** For a platform admin: the organisation opens with a password again. */
export async function liftRequirement(orgId: string): Promise<void> {
	await providers.liftRequirement({ orgId });
}
