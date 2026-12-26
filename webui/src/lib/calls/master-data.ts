import { Code, ConnectError } from '@connectrpc/connect';
import { activities, customers, masterData, projects } from '#lib/api.js';
import { ChangeKind } from '#lib/gen/acta/entries/v1/entries_pb.js';
import {
	MasterDataEntity,
	ProjectStatus,
	type Activity as PbActivity,
	type Customer as PbCustomer,
	type MasterDataSnapshot,
	type Project as PbProject
} from '#lib/gen/acta/entries/v1/master_data_pb.js';
import type { Activity, Customer, Project, TimeEntry } from '#lib/types.js';
import { toEntry } from './entries.js';
import { ms, valueOf, word } from './wire.js';

export interface MasterData {
	customers: Customer[];
	projects: Project[];
	activities: Activity[];
}

export function toCustomer(c: PbCustomer): Customer {
	return {
		id: c.id,
		name: c.name,
		shortName: c.shortName,
		city: c.city,
		color: c.color,
		initials: c.initials,
		agentVia: c.agentVia ?? null
	};
}

export function toProject(p: PbProject): Project {
	return {
		id: p.id,
		title: p.title,
		customerId: p.customerId ?? null,
		status: word(ProjectStatus, p.status) ?? 'active',
		budgetHours: p.budgetHours,
		billable: p.billable,
		lead: p.lead ?? null,
		description: p.description,
		agentVia: p.agentVia ?? null
	};
}

export function toActivity(a: PbActivity): Activity {
	return {
		id: a.id,
		name: a.name,
		color: a.color,
		icon: a.icon ?? null,
		agentVia: a.agentVia ?? null
	};
}

let last: { version: string; data: MasterData } | null = null;

/** All of the active organisation, each by name. Sent only when something changed since. */
export async function loadMasterData(): Promise<MasterData> {
	const res = await masterData.list({ knownVersion: last?.version });
	if (!res.unchanged || !last) {
		last = {
			version: res.version,
			data: {
				customers: res.customers.map(toCustomer),
				projects: res.projects.map(toProject),
				activities: res.activities.map(toActivity)
			}
		};
	}
	return last.data;
}

export interface CustomerInput {
	name: string;
	/** Empty: made from the name. */
	shortName: string;
	city: string;
	color: string;
}

export async function createCustomer(input: CustomerInput): Promise<Customer> {
	return toCustomer((await customers.create(input)).customer!);
}

export async function updateCustomer(id: string, input: CustomerInput): Promise<Customer> {
	return toCustomer((await customers.update({ ...input, id })).customer!);
}

export async function deleteCustomer(id: string): Promise<void> {
	await customers.delete({ id });
}

export interface ProjectInput {
	title: string;
	/** Empty: internal. */
	customerId?: string | null;
	status?: Project['status'];
	budgetHours?: number;
	billable?: boolean;
	lead?: string | null;
	description?: string;
}

const projectFields = (p: ProjectInput) => ({
	...p,
	customerId: p.customerId || undefined,
	status: valueOf(ProjectStatus, p.status),
	lead: p.lead || undefined
});

export async function createProject(input: ProjectInput): Promise<Project> {
	return toProject((await projects.create(projectFields(input))).project!);
}

export async function updateProject(id: string, input: ProjectInput): Promise<Project> {
	return toProject((await projects.update({ ...projectFields(input), id })).project!);
}

export async function deleteProject(id: string): Promise<void> {
	await projects.delete({ id });
}

/** What was booked on a project, over all time. */
export interface ProjectBookings {
	/** The newest, at most `limit`. */
	entries: TimeEntry[];
	/** Sums per person, who booked last first. Members see only their own bookings. */
	people: { userId: string; durationSec: number; billableSec: number; count: number }[];
	/** Of all people, whoever asks: for the budget. */
	spentSec: number;
}

/** `null`: there is no such project in the active organisation. */
export async function loadProjectBookings(
	id: string,
	limit: number
): Promise<ProjectBookings | null> {
	try {
		const res = await projects.get({ id, entryLimit: limit });
		return {
			entries: res.entries.map(toEntry),
			people: res.people
				.toSorted((a, b) => ms(b.lastStartedAt) - ms(a.lastStartedAt))
				.map(({ userId = '', durationSec, billableSec, count }) => ({
					userId,
					durationSec,
					billableSec,
					count
				})),
			spentSec: res.spentSec
		};
	} catch (err) {
		if (ConnectError.from(err).code === Code.NotFound) return null;
		throw err;
	}
}

export interface ActivityInput {
	name: string;
	color: string;
}

export async function createActivity(input: ActivityInput): Promise<Activity> {
	return toActivity((await activities.create(input)).activity!);
}

export async function updateActivity(id: string, input: ActivityInput): Promise<Activity> {
	return toActivity((await activities.update({ ...input, id })).activity!);
}

export async function deleteActivity(id: string): Promise<void> {
	await activities.delete({ id });
}

export type MasterDataKind = 'customer' | 'project' | 'activity';

/** One change of a customer, project or activity (specs/015). */
export interface MasterDataChange {
	seq: number;
	operationId: string;
	kind: 'created' | 'updated' | 'deleted';
	at: number;
	/** `app` or `mcp/<client>`. */
	via: string;
	keyName: string | null;
	actorName: string | null;
	/** The operation this one took back. */
	revertOf: string | null;
	before: Customer | Project | Activity | null;
	after: Customer | Project | Activity | null;
	/** An agent's change whose row is still as it left it. */
	revertible: boolean;
}

function toRow(snapshot: MasterDataSnapshot | undefined): MasterDataChange['before'] {
	const row = snapshot?.row;
	switch (row?.case) {
		case 'customer':
			return toCustomer(row.value);
		case 'project':
			return toProject(row.value);
		case 'activity':
			return toActivity(row.value);
		default:
			return null;
	}
}

/** The changes of one row, newest first. */
export async function masterDataHistory(
	kind: MasterDataKind,
	id: string
): Promise<MasterDataChange[]> {
	const res = await masterData.history({ entity: valueOf(MasterDataEntity, kind), id });
	return res.changes.map((c) => ({
		seq: c.seq,
		operationId: c.operationId,
		kind: word(ChangeKind, c.kind) ?? 'updated',
		at: ms(c.at),
		via: c.via,
		keyName: c.keyName ?? null,
		actorName: c.actorName ?? null,
		revertOf: c.revertOf ?? null,
		before: toRow(c.before),
		after: toRow(c.after),
		revertible: c.revertible
	}));
}

/** Takes back one operation of an agent. */
export async function revertMasterData(operationId: string): Promise<void> {
	await masterData.revert({ operationId });
}
