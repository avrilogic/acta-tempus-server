// The only place that makes clients. Pages import them from here.
import { Code, ConnectError, createClient, type Interceptor } from '@connectrpc/connect';
import { createConnectTransport } from '@connectrpc/connect-web';
import { goto } from '$app/navigation';
import { navigating } from '$app/state';
import { AccountService, FieldErrorSchema } from './gen/acta/accounts/v1/accounts_pb.js';
import { AdminService } from './gen/acta/accounts/v1/admin_pb.js';
import { InvitesService } from './gen/acta/accounts/v1/invites_pb.js';
import { NotificationsService } from './gen/acta/accounts/v1/notifications_pb.js';
import { OrganizationService } from './gen/acta/accounts/v1/organization_pb.js';
import { PeopleService } from './gen/acta/accounts/v1/people_pb.js';
import { ProfileService } from './gen/acta/accounts/v1/profile_pb.js';
import { ProvidersService } from './gen/acta/accounts/v1/providers_pb.js';
import { SessionService } from './gen/acta/accounts/v1/session_pb.js';
import { AgentReportsService, ApiKeysService } from './gen/acta/agents/v1/agents_pb.js';
import { EntriesService } from './gen/acta/entries/v1/entries_pb.js';
import {
	ActivitiesService,
	CustomersService,
	FieldViolationSchema,
	MasterDataService,
	ProjectsService
} from './gen/acta/entries/v1/master_data_pb.js';
import { LiveService, TimerService } from './gen/acta/entries/v1/timer_pb.js';
import { DocumentsService, OrgService, ScreenshotsService } from './gen/acta/files/v1/files_pb.js';
import { HolidaysService } from './gen/acta/leave/v1/holidays_pb.js';
import { LeaveService } from './gen/acta/leave/v1/leave_pb.js';
import { SetupService, SignUpService } from './gen/acta/signup/v1/signup_pb.js';
import { i18n } from './i18n/index.js';
import {
	AttendanceService,
	NotificationRemindersService,
	WorktimeModelsService,
	WorktimeRecordingService,
	WorktimeService,
	WorktimeSpecialDaysService
} from './gen/acta/worktime/v1/worktime_pb.js';
import { forget } from './refresh.svelte.js';

// An expired session sends the browser to the sign-in page and back.
const signInAgain: Interceptor = (next) => async (req) => {
	try {
		return await next(req);
	} catch (err) {
		// `Me` asks whether there is a session at all (lib/frame.ts).
		const { signIn, me } = SessionService.method;
		if (
			ConnectError.from(err).code === Code.Unauthenticated &&
			req.method !== signIn &&
			req.method !== me &&
			location.pathname !== '/login'
		) {
			// Back to where the person was going, not to the page they were leaving.
			const { pathname, search } = navigating.to?.url ?? location;
			forget(); // or the frame would still say who was signed in
			await goto('/login?redirectTo=' + encodeURIComponent(pathname + search));
		}
		throw err;
	}
};

const transport = createConnectTransport({
	baseUrl: typeof location === 'undefined' ? 'http://localhost' : location.origin,
	// Protobuf as it is: smaller than JSON and quicker to read.
	useBinaryFormat: true,
	interceptors: [signInAgain]
});

export const accounts = createClient(AccountService, transport);
export const activities = createClient(ActivitiesService, transport);
export const admin = createClient(AdminService, transport);
export const agentReports = createClient(AgentReportsService, transport);
export const apiKeys = createClient(ApiKeysService, transport);
export const attendance = createClient(AttendanceService, transport);
export const customers = createClient(CustomersService, transport);
export const documents = createClient(DocumentsService, transport);
export const entries = createClient(EntriesService, transport);
export const holidays = createClient(HolidaysService, transport);
export const invites = createClient(InvitesService, transport);
export const leave = createClient(LeaveService, transport);
export const live = createClient(LiveService, transport);
export const masterData = createClient(MasterDataService, transport);
export const notifications = createClient(NotificationsService, transport);
export const org = createClient(OrgService, transport);
export const organization = createClient(OrganizationService, transport);
export const people = createClient(PeopleService, transport);
export const profile = createClient(ProfileService, transport);
export const projects = createClient(ProjectsService, transport);
export const providers = createClient(ProvidersService, transport);
export const reminders = createClient(NotificationRemindersService, transport);
export const screenshots = createClient(ScreenshotsService, transport);
export const session = createClient(SessionService, transport);
export const setup = createClient(SetupService, transport);
export const signUp = createClient(SignUpService, transport);
export const timer = createClient(TimerService, transport);
export const worktime = createClient(WorktimeService, transport);
export const worktimeModels = createClient(WorktimeModelsService, transport);
export const worktimeRecording = createClient(WorktimeRecordingService, transport);
export const worktimeSpecialDays = createClient(WorktimeSpecialDaysService, transport);

/** The message of a failed call, for a toast or an alert. */
export function errorText(err: unknown): string {
	const e = ConnectError.from(err);
	// The browser's own words for "no connection" help nobody.
	if (e.cause instanceof TypeError) return i18n.t('errors.offline');
	return e.rawMessage || i18n.t('errors.failed');
}

/** Message of a failed call, for display; `fallback` when it has none. */
export function errorMessage(err: unknown, fallback: string): string {
	return (err instanceof ConnectError && err.rawMessage) || fallback;
}

/** What a refused form says about its fields, by the name of the field. */
export function fieldErrors(err: unknown): Record<string, string> {
	const e = ConnectError.from(err);
	return Object.fromEntries([
		...e.findDetails(FieldViolationSchema).map((d) => [d.field, e.rawMessage]),
		...e.findDetails(FieldErrorSchema).map((d) => [d.field, d.message])
	]);
}

/** Whether somebody else changed the thing in the meantime. */
export function isStale(err: unknown): boolean {
	return ConnectError.from(err).code === Code.Aborted;
}
