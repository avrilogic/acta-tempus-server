import { setup, signUp as signUpCalls } from '#lib/api.js';

/** Whether an account needs an invitation or a link. */
export async function byInvitationOnly(): Promise<boolean> {
	return (await signUpCalls.status({})).byInvitationOnly;
}

/** A new account, signed in at once; with `inviteToken` a member of that organisation. */
export async function signUp(account: {
	firstName: string;
	lastName: string;
	email: string;
	password: string;
	inviteToken?: string;
}): Promise<void> {
	await signUpCalls.signUp(account);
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
