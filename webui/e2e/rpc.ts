import {
	create,
	type DescEnum,
	type DescField,
	type DescMessage,
	type DescMethodUnary,
	type DescService,
	type Message
} from '@bufbuild/protobuf';
import { timestampFromMs, timestampMs, type Timestamp } from '@bufbuild/protobuf/wkt';
import { Code, ConnectError } from '@connectrpc/connect';
import { createConnectTransport } from '@connectrpc/connect-web';
import type { APIRequestContext } from '@playwright/test';
import { readdirSync } from 'node:fs';

/**
 * Calls of the contract for the tests, by plain names and objects:
 * `api(request, 'timer.start', { projectId })` is `TimerService/Start`. Instants
 * are epoch ms, enums their words in lower case, what is absent is `null`. The
 * calls travel as the pages send them: the generated client, binary.
 */

type Data = Record<string, unknown>;

type Moved = {
	to?: string;
	/** What a test says → the request of the contract. */
	ask?: (input: Data) => Data;
	/** The answer → what the pages get today. */
	answer?: (data: Data) => unknown;
};

const idOf = (key: string, row: string) => (d: Data) => ({ [key]: (d[row] as Data).id });
const field = (key: string) => (d: Data) => d[key];
/** `null` in a patch: absent means "unchanged", so taking a value away has a flag. */
const clearing =
	(flags: Record<string, string>) =>
	(input: Data): Data =>
		Object.fromEntries(
			Object.entries(input).map(([k, v]) => (v === null && flags[k] ? [flags[k], true] : [k, v]))
		);
/** The same for a text: `null` is the empty one. */
const emptied =
	(key: string) =>
	(input: Data): Data =>
		input[key] === null ? { ...input, [key]: '' } : input;

/** Calls that moved, take something else or answered with something else than an object. */
const MOVED: Record<string, Moved> = {
	'account.memberships': { answer: field('memberships') },
	'apiKeys.list': { answer: field('keys') },
	'apiKeys.update': { ask: clearing({ writeWindowDays: 'writeWindowUnlimited' }) },
	'documents.list': { answer: field('documents') },
	'entries.history': { answer: field('changes') },
	'entries.revert': { answer: (d) => ({ ok: true, ...d }) },
	'entries.update': { ask: emptied('activityId') },
	'leave.balance': { answer: field('balance') },
	'leave.get': { answer: field('leave') },
	'leave.list': { answer: field('leaves') },
	'leave.pending': { answer: field('requests') },
	'leave.setYear': {
		ask: (input) => ({
			...clearing({ overrideDays: 'clearOverrideDays', carryIn: 'clearCarryIn' })(input),
			...(input.carryoverUntil === null ? { carryoverUntil: '' } : {})
		})
	},
	'masterData.history': {
		// A snapshot names the kind of its row.
		answer: (d) => {
			const row = (s: Data | null) => s && (s.customer ?? s.project ?? s.activity);
			return (d.changes as Data[]).map((c) => ({
				...c,
				before: row(c.before as Data | null),
				after: row(c.after as Data | null)
			}));
		}
	},
	'notifications.list': { answer: field('notifications') },
	'notifications.unreadCount': { answer: field('count') },
	'notifications.runReminders': { to: 'NotificationRemindersService/Run' },
	'onboarding.addActivity': { to: 'ActivitiesService/Create', answer: idOf('id', 'activity') },
	'onboarding.saveCustomer': {
		to: 'CustomersService/Create',
		answer: idOf('customerId', 'customer')
	},
	'onboarding.saveProject': { to: 'ProjectsService/Create', answer: idOf('projectId', 'project') },
	'onboarding.saveWorktime': { to: 'SetupService/SaveWorktime' },
	'onboarding.complete': { to: 'SetupService/Finish' },
	'onboarding.skip': { to: 'SetupService/Finish' },
	'screenshots.list': { answer: field('screenshots') },
	// The clock's button opens the last of the booked entries.
	'timer.stop': { answer: (d) => ({ ...d, entry: (d.entries as Data[]).at(-1) }) },
	'timer.update': {
		ask: (input) => clearing({ billable: 'clearBillable' })(emptied('activityId')(input))
	},
	'worktime.contractsForUser': { answer: field('contracts') },
	'worktime.models.list': { answer: field('models') },
	'worktime.models.update': {
		ask: clearing({
			weeklyHours: 'clearWeeklyHours',
			workDays: 'clearWorkDays',
			leaveDays: 'clearLeaveDays'
		})
	},
	'worktime.specialDays.list': { answer: field('specialDays') },
	'worktime.updateLeaveSettings': { ask: clearing({ defaultLeaveDays: 'clearDefaultLeaveDays' }) }
};

/** Words the tests write as the pages do. */
const WORDS: Record<string, string> = {
	not_employed: 'notEmployed',
	non_work_day: 'nonWorkDay',
	joined_second_half: 'joinedSecondHalf',
	left_before_waiting: 'leftBeforeWaiting',
	left_first_half: 'leftFirstHalf',
	open_timer: 'openTimer',
	projects_over_presence: 'projectsOverPresence'
};

function reword(value: unknown): unknown {
	if (typeof value === 'string') return WORDS[value] ?? value;
	if (Array.isArray(value)) return value.map(reword);
	if (value && typeof value === 'object') {
		return Object.fromEntries(Object.entries(value).map(([k, v]) => [k, reword(v)]));
	}
	return value;
}

/** The HTTP status that says the same as the code of a refusal. */
const STATUS: Partial<Record<Code, number>> = {
	[Code.InvalidArgument]: 400,
	[Code.Unauthenticated]: 401,
	[Code.PermissionDenied]: 403,
	[Code.NotFound]: 404,
	[Code.Aborted]: 409,
	[Code.ResourceExhausted]: 429,
	[Code.Unavailable]: 503
};

const enumValue = (desc: DescEnum, word: unknown) =>
	desc.values.find((v) => v.localName === String(word).toUpperCase())?.number ??
	fail(`${desc.typeName} has no ${word}`);
const enumWord = (desc: DescEnum, n: unknown) =>
	n === 0 ? null : desc.values.find((v) => v.number === n)?.localName.toLowerCase();

function fail(message: string): never {
	throw new Error(message);
}

/** A plain object (instants in ms, words for enums) → what `create` takes. */
function toInit(desc: DescMessage, value: Data): Data {
	const init: Data = {};
	for (const [key, v] of Object.entries(value)) {
		if (v === null || v === undefined) continue;
		const field = desc.field[key] ?? fail(`${desc.typeName} has no field ${key}`);
		const one = (v: unknown) => {
			if (field.message?.typeName === 'google.protobuf.Timestamp')
				return timestampFromMs(+(v as number));
			if (field.message) return create(field.message, toInit(field.message, v as Data));
			return field.enum && typeof v !== 'number' ? enumValue(field.enum, v) : v;
		};
		const all = (rows: Data) =>
			Object.fromEntries(Object.entries(rows).map(([k, x]) => [k, one(x)]));
		const made = Array.isArray(v)
			? v.map(one)
			: field.fieldKind === 'map'
				? all(v as Data)
				: one(v);
		if (field.oneof) init[field.oneof.localName] = { case: key, value: made };
		else init[key] = made;
	}
	return init;
}

/** A message → a plain object; `null` for what is absent. */
function toPlain(desc: DescMessage, message: Message): Data {
	const one = (field: DescField, v: unknown): unknown => {
		if (v === undefined) return null;
		if (field.message?.typeName === 'google.protobuf.Timestamp') return timestampMs(v as Timestamp);
		// protobuf-es holds a Struct as plain JSON already.
		if (field.message?.typeName === 'google.protobuf.Struct') return v;
		if (field.message) return toPlain(field.message, v as Message);
		return field.enum ? enumWord(field.enum, v) : v;
	};
	const data = message as unknown as Data;
	return Object.fromEntries(
		desc.fields.map((field) => {
			const choice =
				field.oneof && (data[field.oneof.localName] as { case?: string; value?: unknown });
			const v = choice
				? choice.case === field.localName
					? choice.value
					: undefined
				: data[field.localName];
			if (field.fieldKind === 'map') {
				const rows = Object.entries(v as Data).map(([k, x]) => [k, one(field, x)]);
				return [field.localName, Object.fromEntries(rows)];
			}
			return [field.localName, Array.isArray(v) ? v.map((x) => one(field, x)) : one(field, v)];
		})
	);
}

let services: Promise<Map<string, DescService>> | null = null;

async function load(): Promise<Map<string, DescService>> {
	const root = new URL('../src/lib/gen/acta/', import.meta.url);
	const found = new Map<string, DescService>();
	for (const file of readdirSync(root, { recursive: true, encoding: 'utf8' })) {
		if (!file.endsWith('.ts')) continue;
		const module = await import(new URL(file.replaceAll('\\', '/'), root).href);
		for (const value of Object.values(module) as { kind?: string }[]) {
			if (value.kind === 'service') found.set((value as DescService).name, value as DescService);
		}
	}
	return found;
}

/** The generated client's transport over the session of a test's browser. */
const transportOf = (request: APIRequestContext) =>
	createConnectTransport({
		baseUrl: 'http://test',
		useBinaryFormat: true,
		fetch: async (url, init) => {
			const res = await request.post(new URL(String(url)).pathname, {
				headers: Object.fromEntries(new Headers(init?.headers)),
				data: Buffer.from(init?.body as Uint8Array)
			});
			return new Response(new Uint8Array(await res.body()), {
				status: res.status(),
				headers: res.headers()
			});
		}
	});

const pascal = (s: string) => s[0].toUpperCase() + s.slice(1);

type Answer = {
	status: number;
	/** Whatever the method answers: a test reads what it expects. */
	// oxlint-disable-next-line typescript/no-explicit-any
	data: any;
	error?: { message: string; code: string };
};

export async function api(
	request: APIRequestContext,
	path: string,
	input?: unknown
): Promise<Answer> {
	const parts = path.split('.').map(pascal);
	const last = parts.pop()!;
	const moved = MOVED[path] ?? {};
	const [name, rpc] = (moved.to ?? `${parts.join('')}Service/${last}`).split('/');
	const method = (await (services ??= load())).get(name)?.methods.find((m) => m.name === rpc);
	if (method?.methodKind !== 'unary') return fail(`the contract has no ${name}/${rpc} for ${path}`);

	const asked = (moved.ask ?? ((i: Data) => i))((input ?? {}) as Data);
	try {
		const res = await transportOf(request).unary(
			method as DescMethodUnary,
			undefined,
			undefined,
			undefined,
			toInit(method.input, asked)
		);
		const plain = reword(toPlain(method.output, res.message)) as Data;
		return { status: 200, data: moved.answer ? moved.answer(plain) : plain };
	} catch (err) {
		if (!(err instanceof ConnectError)) throw err;
		const error = { message: err.rawMessage, code: Code[err.code] };
		return { status: STATUS[err.code] ?? 500, data: undefined, error };
	}
}
