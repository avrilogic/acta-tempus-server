/** How working time is recorded on a day: from the booked entries or with the Stempeluhr. */
export type RecordingMode = 'entries' | 'clock';
/** Which setting says so; `default` when there is none. */
export type ModeSource = 'person' | 'model' | 'organisation' | 'default';
/** Breaks and open ends worth a look (specs/012 R6). */
export type DayHint = 'break' | 'continuous' | 'openTimer' | 'projectsOverPresence';

export type OrgKind = 'personal' | 'team';
export type AccountKind = 'solo' | 'team';
/** Organisation role; platform admin is `isSuperadmin`. */
export type Role = 'orgadmin' | 'member' | 'solo';
export type OnboardingVariant = 'solo' | 'orgadmin';

export interface Organization {
	id: string;
	name: string;
	slug: string;
	weeklyHoursTarget: number;
	workDays: number[]; // 1=Mo … 7=So
	logoPath: string | null;
	primaryColor: string;
	secondaryColor: string;
	kind: OrgKind;
	screenshotsEnabled: boolean;
	defaultLocale: 'de' | 'en';
	/** Team organisations: leave needs approval (specs/010 D8). */
	leaveApproval: boolean;
	/** Carry-over deadline MM-DD; '' = none. */
	leaveCarryoverUntil: string;
	/** Proposed leave days for new contracts. */
	defaultLeaveDays: number | null;
	/** Agents over API keys: team organisations only (specs/013). */
	agentAccess: boolean;
	agentWriteWindowMax: number;
	createdAt: number;
}

export interface Membership {
	orgId: string;
	name: string;
	slug: string;
	kind: OrgKind;
	primaryColor: string;
	role: Role;
	joinedAt: number;
}

export interface UploadPolicy {
	enabled: boolean;
	/** Why uploads are off: switched off for the platform or for this organisation. */
	reason: 'platform' | 'organization' | null;
	maxFileBytes: number;
	/** 0 = unlimited. */
	quotaBytes: number;
	usedBytes: number;
}

/** Somebody of the active organisation. */
export interface User {
	id: string;
	email: string;
	username: string;
	firstName: string;
	lastName: string;
	/** `member` also for somebody who is none any more. */
	role: Role;
	isSuperadmin: boolean;
	accountKind: AccountKind;
	initials: string;
	color: string;
	jobTitle: string;
	/** False: has left, but has bookings here. */
	isMember: boolean;
}

export interface Activity {
	id: string;
	name: string;
	color: string;
	icon: string | null;
	/** The agent that changed it last (specs/015), for the marker. */
	agentVia?: string | null;
}

export interface Customer {
	id: string;
	name: string;
	shortName: string;
	city: string;
	color: string;
	initials: string;
	/** The agent that changed it last (specs/015), for the marker. */
	agentVia?: string | null;
}

export interface Project {
	id: string;
	title: string;
	customerId: string | null;
	status: 'active' | 'paused' | 'internal' | 'done';
	budgetHours: number;
	billable: boolean;
	lead: string | null;
	description: string;
	/** The agent that changed it last (specs/015), for the marker. */
	agentVia?: string | null;
}

export interface TimeEntry {
	id: string;
	userId: string;
	projectId: string;
	activityId: string | null;
	date: Date;
	startedAt: number;
	durationSec: number;
	description: string;
	billable: boolean;
	transferred: boolean;
	/** Incremented by every write (specs/013); optional where rows are built by hand. */
	version?: number;
	/** `mcp/<client>` when an agent made the last change (specs/013 R10). */
	agentVia?: string | null;
	/** Attachments; set where the entries are loaded with counts (layout). */
	documentCount?: number;
}

/** Rights of an API key (specs/013 FR-003). */
export type ApiKeyScope = 'read' | 'describe' | 'book' | 'clock' | 'computer' | 'masterdata';
export type ApiKeyState = 'active' | 'expired' | 'revoked' | 'inactive';

export interface CurrentUser {
	id: string;
	email: string;
	username: string;
	firstName: string;
	lastName: string;
	role: Role;
	isSuperadmin: boolean;
	accountKind: AccountKind;
	orgId: string | null;
	initials: string;
	color: string;
	jobTitle: string;
	locale: 'de' | 'en' | null;
}

export interface Document {
	id: string;
	/** Every document belongs to a project; entry attachments also to an entry. */
	projectId: string | null;
	entryId: string | null;
	orgId: string;
	userId: string;
	filename: string;
	mimeType: string;
	size: number;
	createdAt: number;
}

export interface WorkTimeContract {
	id: string;
	userId: string;
	orgId: string;
	validFrom: number; // epoch ms (local midnight)
	weeklyHoursTarget: number; // 0 = ausgeschieden
	note: string;
	/** Leave days per year; null = no leave account (specs/010). */
	leaveDaysPerYear: number | null;
	/** ISO weekdays; null = the organisation's. */
	workDays: number[] | null;
	/** Personal organisations: another employer starts a new employment. */
	employer: string;
	createdAt: number;
}

export interface AttendanceRecord {
	id: string;
	userId: string;
	orgId: string;
	date: Date;
	type: 'work' | 'business_trip';
	clockedIn: number;
	clockedOut: number | null;
	note: string;
	unresolved: boolean;
	createdAt: number;
	updatedAt: number;
}

export interface WorkAbsence {
	id: string;
	orgId: string;
	userId: string | null; // null = organisation-wide holiday
	date: Date;
	type: 'vacation' | 'holiday' | 'sick' | 'other';
	halfDay: boolean;
	note: string;
	/** Leave from a company closure (specs/010 D6): shown, not deleted by the person. */
	kind?: 'closure';
}

export interface AttendanceDay {
	date: Date;
	records: AttendanceRecord[];
	absence: WorkAbsence | null;
	isWorkDay: boolean;
	isEmployed: boolean; // active work contract on this day
	targetSec: number; // daily target in seconds (0 on holidays/weekends, halved on half holidays)
	creditSec: number; // part of the target covered by leave/sickness/other (specs/010)
	actualSec: number; // worked time of the day's mode (specs/012)
	saldoSec: number; // actualSec + creditSec - targetSec
	/** How the day was counted (specs/012 R4) and why. */
	mode: RecordingMode;
	modeSource: ModeSource;
	modelName: string | null;
	/** Finished clock records of the day. */
	presenceSec: number;
	/** Union of the project entries in the day (+ the running timer today). */
	entriesSec: number;
	/** The counted source as merged blocks [startMs, endMs]. */
	blocks: [number, number][];
	firstStart: number | null;
	lastEnd: number | null;
	breakSec: number;
	hints: DayHint[];
}

/** A row of a recording-mode timeline (organisation default or model). */
export interface RecordingModeRow {
	id: string;
	modelId: string | null;
	validFrom: string; // YYYY-MM-DD
	mode: RecordingMode;
}

/** A person's work-time setting from a day on (specs/012 R4). */
export interface WorkAssignmentRow {
	id: string;
	userId: string;
	validFrom: string; // YYYY-MM-DD
	modelId: string | null;
	mode: RecordingMode | null;
}

/** A work-time model of a team organisation (specs/012 Q1). */
export interface WorkModel {
	id: string;
	name: string;
	/** Mode valid today. */
	mode: RecordingMode;
	modes: RecordingModeRow[];
	weeklyHours: number | null;
	workDays: number[] | null;
	leaveDays: number | null;
	/** People assigned to it today. */
	people: number;
}

export interface HolidayRegion {
	id: string;
	countryCode: string;
	countryName: string;
	subdivisionCode: string | null;
	subdivisionName: string | null;
	lastSyncedAt: number | null;
}

export interface ImportedHoliday {
	id: string;
	regionId: string;
	date: string; // YYYY-MM-DD
	name: string;
	/** A special day of the whole organisation replaces it. */
	isOverridden: boolean;
}

export interface HolidaySyncConfig {
	cronSchedule: string;
	isActive: boolean;
	yearsAhead: number;
	lastRunAt: number | null;
	lastRunStatus: 'success' | 'error' | null;
	lastRunMessage: string | null;
}

export interface SaveModalData {
	entryId?: string;
	projectId: string | null;
	activityId?: string | null;
	durationMs: number;
	startedAt?: number;
	description: string;
	billable?: boolean;
	fromTimer?: boolean;
	/** `mcp/<client>` when an agent changed the entry last (specs/013). */
	agentVia?: string | null;
	/** Opened from the entry menu's "Verlauf": the history starts expanded. */
	showHistory?: boolean;
}

/** Server-side stopwatch of the current user (`timer.*` procedures). */
export interface TimerState {
	state: 'running' | 'paused';
	projectId: string;
	activityId: string | null;
	description: string;
	/** null = the project's default when stopping (specs/008). */
	billable: boolean | null;
	/** First start, epoch ms — becomes the entry's start time. */
	startedAt: number;
	/** Start of the current running segment; null while paused. */
	segmentStartedAt: number | null;
	accumulatedMs: number;
	version: number;
}
