import { worktime, worktimeModels, worktimeRecording } from '#lib/api.js';
import {
	DefaultsSource,
	ModeSource as PbModeSource,
	RecordingMode as PbRecordingMode,
	SpecialDayKind,
	type Assignment as PbAssignment,
	type ModeRow as PbModeRow,
	type RecordingToday as PbRecordingToday,
	type SpecialDay as PbSpecialDay,
	type WorkTimeContract as PbContract
} from '#lib/gen/acta/worktime/v1/worktime_pb.js';
import type { SpecialDayLike } from '#lib/leave/days.js';
import type { WorktimeSettings } from '#lib/schemas/worktime.js';
import type {
	ModeSource,
	RecordingMode,
	RecordingModeRow,
	WorkAssignmentRow,
	WorkModel,
	WorkTimeContract
} from '#lib/types.js';
import { ms, valueOf, word } from './wire.js';

/** Empty: the organisation's working days. */
const daysOrNull = (days: number[]) => (days.length > 0 ? days : null);

// ── Settings of the organisation ────────────────────────────────────────────

function toSpecialDay(d: PbSpecialDay): SpecialDayLike {
	return {
		id: d.id,
		userId: d.userId ?? null,
		kind: word(SpecialDayKind, d.kind) ?? 'holiday',
		halfDay: d.halfDay,
		dateFrom: d.dateFrom,
		dateTo: d.dateTo,
		yearly: d.yearly,
		note: d.note
	};
}

/**
 * What the work-time settings show besides the organisation itself; empty for
 * whoever does not keep the special days.
 */
export async function loadSpecialDays(): Promise<{
	specialDays: SpecialDayLike[];
	members: { id: string; name: string }[];
}> {
	const res = await worktime.getSettings({});
	return {
		specialDays: res.specialDays.map(toSpecialDay),
		members: res.members.map(({ id, name }) => ({ id, name }))
	};
}

/** A personal organisation keeps only the working days. */
export async function updateWorktimeSettings(settings: WorktimeSettings): Promise<void> {
	await worktime.updateSettings(settings);
}

// ── Contracts ───────────────────────────────────────────────────────────────

function toContract(c: PbContract): WorkTimeContract {
	return {
		id: c.id,
		userId: c.userId,
		orgId: c.orgId,
		validFrom: ms(c.validFrom),
		weeklyHoursTarget: c.weeklyHoursTarget,
		note: c.note,
		leaveDaysPerYear: c.leaveDaysPerYear ?? null,
		workDays: daysOrNull(c.workDays),
		employer: c.employer,
		createdAt: ms(c.createdAt)
	};
}

export interface OwnContracts {
	/** By their first day. */
	contracts: WorkTimeContract[];
	/** Members of a team see theirs, its admins keep them (specs/010 D9). */
	contractsEditable: boolean;
	/** Of the contract valid today. */
	activeWeeklyHours: number | null;
}

export async function loadOwnContracts(): Promise<OwnContracts> {
	const res = await worktime.getOwnContracts({});
	return {
		contracts: res.contracts.map(toContract),
		contractsEditable: res.contractsEditable,
		activeWeeklyHours: res.activeWeeklyHours ?? null
	};
}

/** The contracts of a member, by their first day. */
export async function contractsOf(userId: string): Promise<WorkTimeContract[]> {
	return (await worktime.contractsForUser({ userId })).contracts.map(toContract);
}

export interface ContractInput {
	/** Another member; without it the own contract. */
	userId?: string;
	/** YYYY-MM-DD; a row that starts on this day is replaced. */
	validFrom: string;
	/** 0: leaves the organisation. */
	weeklyHoursTarget: number;
	note: string;
	/** `null`: no leave account. */
	leaveDaysPerYear: number | null;
	/** `null`: the organisation's. */
	workDays: number[] | null;
	/** Kept in a personal organisation only. */
	employer?: string;
}

export async function saveContract(contract: ContractInput): Promise<void> {
	await worktime.upsertContract({
		...contract,
		leaveDaysPerYear: contract.leaveDaysPerYear ?? undefined,
		workDays: contract.workDays ?? []
	});
}

export async function deleteContract(id: string): Promise<void> {
	await worktime.deleteContract({ id });
}

/** What a new contract row starts with (specs/012 R12). */
export interface ContractDefaults {
	weeklyHours: number;
	/** `null`: the organisation's. */
	workDays: number[] | null;
	leaveDays: number | null;
	source: 'model' | 'contract' | 'organisation';
}

/** `validFrom` is `YYYY-MM-DD`; without `userId` for the own contract. */
export async function contractDefaults(
	validFrom: string,
	userId?: string
): Promise<ContractDefaults> {
	const res = await worktime.contractDefaults({ validFrom, userId });
	return {
		weeklyHours: res.weeklyHours,
		workDays: daysOrNull(res.workDays),
		leaveDays: res.leaveDays ?? null,
		source: word(DefaultsSource, res.source) ?? 'organisation'
	};
}

// ── How working time is recorded ────────────────────────────────────────────

/** How somebody records today, and which setting says so. */
export interface RecordingToday {
	mode: RecordingMode;
	source: ModeSource;
	modelName: string | null;
}

function toRecordingToday(r: PbRecordingToday | undefined): RecordingToday {
	return {
		mode: word(PbRecordingMode, r?.mode ?? 0) ?? 'entries',
		source: word(PbModeSource, r?.source ?? 0) ?? 'default',
		modelName: r?.modelName ?? null
	};
}

export interface MemberWorktime {
	recording: RecordingToday;
	hasContract: boolean;
	/** Of the contract valid today. */
	activeWeeklyHours: number | null;
	activeContractId: string | null;
}

/** Of every member of the organisation, by the person's id. */
export async function loadMemberWorktimes(): Promise<Map<string, MemberWorktime>> {
	const { members } = await worktime.listMemberWorktimes({});
	return new Map(
		members.map((m) => [
			m.userId,
			{
				recording: toRecordingToday(m.recording),
				hasContract: m.hasContract,
				activeWeeklyHours: m.activeWeeklyHours ?? null,
				activeContractId: m.activeContractId ?? null
			}
		])
	);
}

const toModeRow = (r: PbModeRow): RecordingModeRow => ({
	id: r.id,
	modelId: r.modelId ?? null,
	validFrom: r.validFrom,
	mode: word(PbRecordingMode, r.mode) ?? 'entries'
});

const toAssignment = (a: PbAssignment): WorkAssignmentRow => ({
	id: a.id,
	userId: a.userId,
	validFrom: a.validFrom,
	modelId: a.modelId ?? null,
	mode: word(PbRecordingMode, a.mode)
});

export interface Recording {
	today: RecordingToday;
	/** The organisation's default from which day on. */
	organisation: RecordingModeRow[];
	/** The person's own settings. */
	person: WorkAssignmentRow[];
	models: { id: string; name: string }[];
	/** The caller may change the person's rows. */
	editable: boolean;
	/** The caller may change the organisation's rows. */
	defaultEditable: boolean;
}

/** Of a member, or without `userId` the own one. */
export async function loadRecording(userId?: string): Promise<Recording> {
	const res = await worktimeRecording.get({ userId });
	return {
		today: toRecordingToday(res.today),
		organisation: res.organisation.map(toModeRow),
		person: res.person.map(toAssignment),
		models: res.models.map(({ id, name }) => ({ id, name })),
		editable: res.editable,
		defaultEditable: res.defaultEditable
	};
}

/** The organisation records this way from a day on (`YYYY-MM-DD`). */
export async function setDefaultMode(validFrom: string, mode: RecordingMode): Promise<void> {
	await worktimeRecording.setDefault({ validFrom, mode: valueOf(PbRecordingMode, mode) });
}

export async function deleteDefaultMode(id: string): Promise<void> {
	await worktimeRecording.deleteDefault({ id });
}

/** A person's setting from a day on; a row that starts on this day is replaced. */
export async function setPersonRecording(setting: {
	userId: string;
	/** YYYY-MM-DD */
	validFrom: string;
	modelId: string | null;
	/** `null`: as the model or the organisation has it. */
	mode: RecordingMode | null;
	/** Also a contract from that day with the model's values. */
	createContract: boolean;
}): Promise<void> {
	await worktimeRecording.setPerson({
		...setting,
		modelId: setting.modelId ?? undefined,
		mode: valueOf(PbRecordingMode, setting.mode)
	});
}

export async function deletePersonRecording(id: string): Promise<void> {
	await worktimeRecording.deletePerson({ id });
}

// ── Work-time models ────────────────────────────────────────────────────────

/** By name; none in a personal organisation. */
export async function listModels(): Promise<WorkModel[]> {
	return (await worktimeModels.list({})).models.map((m) => ({
		id: m.id,
		name: m.name,
		mode: word(PbRecordingMode, m.mode) ?? 'entries',
		modes: m.modes.map(toModeRow),
		weeklyHours: m.weeklyHours ?? null,
		workDays: daysOrNull(m.workDays),
		leaveDays: m.leaveDays ?? null,
		people: m.people
	}));
}

/** What a new contract starts with; `null`: as the organisation has it. */
export interface ModelInput {
	name: string;
	weeklyHours: number | null;
	workDays: number[] | null;
	leaveDays: number | null;
}

const modelFields = (m: ModelInput) => ({
	name: m.name,
	weeklyHours: m.weeklyHours ?? undefined,
	workDays: m.workDays ?? [],
	leaveDays: m.leaveDays ?? undefined
});

export async function createModel(model: ModelInput, mode: RecordingMode): Promise<void> {
	await worktimeModels.create({ ...modelFields(model), mode: valueOf(PbRecordingMode, mode) });
}

export async function updateModel(id: string, model: ModelInput): Promise<void> {
	await worktimeModels.update({
		...modelFields(model),
		id,
		clearWeeklyHours: model.weeklyHours === null,
		clearWorkDays: model.workDays === null,
		clearLeaveDays: model.leaveDays === null
	});
}

export async function deleteModel(id: string): Promise<void> {
	await worktimeModels.delete({ id });
}

/** The model records this way from a day on (`YYYY-MM-DD`). */
export async function setModelMode(
	id: string,
	validFrom: string,
	mode: RecordingMode
): Promise<void> {
	await worktimeModels.setMode({ id, validFrom, mode: valueOf(PbRecordingMode, mode) });
}

/** `id` is the row's. */
export async function deleteModelMode(id: string): Promise<void> {
	await worktimeModels.deleteMode({ id });
}
