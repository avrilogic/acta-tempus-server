import { setup, signUp as signUpCalls } from '#lib/api.js';

/** What this installation offers to somebody without an account. */
export interface SignUpStatus {
	/** An account needs an invitation or a link, an organisation the platform's admin. */
	byInvitationOnly: boolean;
	/** Codes for a sign-up and for a forgotten password. */
	sendsMail: boolean;
	/** The organisations are at `<slug>.<host>`, not at `/enter/<slug>`. */
	orgHosts: boolean;
	/** People per organisation; 0: unlimited. */
	orgSeats: number;
	/** The name of the provider people can sign in with; empty: there is none. */
	provider: string;
	/** Of whoever runs this installation; empty: there is none. */
	imprintUrl: string;
	privacyUrl: string;
}

export async function signUpStatus(): Promise<SignUpStatus> {
	const { byInvitationOnly, sendsMail, orgHosts, orgSeats, provider, imprintUrl, privacyUrl } =
		await signUpCalls.status({});
	return { byInvitationOnly, sendsMail, orgHosts, orgSeats, provider, imprintUrl, privacyUrl };
}

/**
 * A new account, signed in at once: with `inviteToken` a member of that
 * organisation, with `orgName` the org admin of a new one. True: a code is on
 * its way by mail and nothing is made before the same call brings it.
 */
export async function signUp(account: {
	firstName: string;
	lastName: string;
	email: string;
	password: string;
	inviteToken?: string;
	orgName?: string;
	/** Empty: made from the name. */
	orgSlug?: string;
	code?: string;
	/** Back from a provider: no password, and connected with it. */
	arrived?: boolean;
}): Promise<boolean> {
	return (await signUpCalls.signUp(account)).codeSent;
}

/** The address an organisation would get, and why it cannot have it. */
export async function checkAddress(
	name: string,
	slug: string
): Promise<{ slug: string; problem: string }> {
	const answer = await signUpCalls.checkAddress({ name, slug });
	return { slug: answer.slug, problem: answer.problem };
}

/** A further team organisation with the caller as org admin; it is the active one now. */
export async function createOrganization(name: string, slug: string): Promise<void> {
	await signUpCalls.createOrganization({ name, slug });
}

/** The setup's step "Arbeitszeit"; `workDays` are 1 (Monday) to 7. */
export async function saveWorktime(worktime: {
	weeklyHoursTarget: number;
	workDays: number[];
}): Promise<void> {
	await setup.saveWorktime(worktime);
}

/** The setup is done or skipped. */
export async function finishSetup(): Promise<void> {
	await setup.finish({});
}
