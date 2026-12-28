import { test, expect, type Page } from '@playwright/test';
import { SEED, api, freshPage, login, register, setPlatform } from './helpers';
import { sql } from './db';

test.describe('tRPC API', () => {
	test('rejects anonymous calls', async ({ request }) => {
		const r = await api(request, 'attendance.calendarMonth', { year: 2026, month: 1 });
		expect(r.status).toBe(401);
	});

	test('entries: create, update, delete', async ({ page }) => {
		await login(page, SEED.member);
		const created = await api(page.request, 'entries.create', {
			projectId: 'p-7211',
			durationSec: 1800,
			description: 'API-Test'
		});
		expect(created.status).toBe(200);
		const id = created.data.id as string;
		expect(id).toMatch(/^e-[0-9a-f-]{36}$/);

		const updated = await api(page.request, 'entries.update', {
			id,
			durationSec: 2400
		});
		expect(updated.status).toBe(200);

		const deleted = await api(page.request, 'entries.delete', { id });
		expect(deleted.status).toBe(200);
		const again = await api(page.request, 'entries.delete', { id });
		expect(again.status).toBe(404);
	});

	test('entries: a new start moves the day, list returns the own range (specs/009)', async ({
		page
	}) => {
		await login(page, SEED.member);
		const monday9 = new Date(2026, 10, 16, 9, 0).getTime();
		const created = await api(page.request, 'entries.create', {
			projectId: 'p-7211',
			startedAt: monday9,
			durationSec: 3600,
			description: 'API-Tag verschieben'
		});
		expect(created.status).toBe(200);
		const id = created.data.id as string;

		const tuesday9 = new Date(2026, 10, 17, 9, 0).getTime();
		expect((await api(page.request, 'entries.update', { id, startedAt: tuesday9 })).status).toBe(
			200
		);

		const week = await api(page.request, 'entries.list', {
			from: new Date(2026, 10, 16).getTime(),
			to: new Date(2026, 10, 23).getTime()
		});
		expect(week.status).toBe(200);
		const moved = week.data.entries.find((e: { id: string }) => e.id === id);
		expect(moved.startedAt).toBe(tuesday9);
		// The day follows the start — before the fix it stayed on Monday.
		expect(new Date(moved.date).getDate()).toBe(17);

		// Monday alone no longer has it.
		const monday = await api(page.request, 'entries.list', {
			from: new Date(2026, 10, 16).getTime(),
			to: new Date(2026, 10, 17).getTime()
		});
		expect(monday.data.entries.map((e: { id: string }) => e.id)).not.toContain(id);

		// A range longer than six weeks is refused.
		const tooLong = await api(page.request, 'entries.list', {
			from: new Date(2026, 0, 1).getTime(),
			to: new Date(2026, 6, 1).getTime()
		});
		expect(tooLong.status).toBe(400);

		await api(page.request, 'entries.delete', { id });
	});

	test('timer: start in the past, move the start, book it (specs/008)', async ({ page }) => {
		await login(page, SEED.member);
		const get = async () => (await api(page.request, 'timer.get')).data;
		const existing = (await get()).timer;
		if (existing) await api(page.request, 'timer.stop', { version: existing.version });

		const MIN = 60_000;
		// Future and more than a day back are refused.
		for (const startedAt of [Date.now() + 10 * MIN, Date.now() - 25 * 60 * MIN]) {
			const r = await api(page.request, 'timer.start', {
				projectId: 'p-7211',
				startedAt
			});
			expect(r.status).toBe(400);
		}

		const start = Date.now() - 30 * MIN;
		const started = await api(page.request, 'timer.start', {
			projectId: 'p-7211',
			startedAt: start,
			description: 'Vergessen zu starten',
			billable: false
		});
		expect(started.status).toBe(200);
		expect(started.data.timer.startedAt).toBe(start);
		expect(started.data.timer.billable).toBe(false);

		// Ten minutes earlier: ten minutes more on the clock, still running.
		const earlier = start - 10 * MIN;
		const moved = await api(page.request, 'timer.update', {
			version: started.data.timer.version,
			startedAt: earlier,
			description: 'Nachgetragen'
		});
		expect(moved.status).toBe(200);
		const t = moved.data.timer;
		expect(t.state).toBe('running');
		expect(t.startedAt).toBe(earlier);
		const elapsed = t.accumulatedMs + (moved.data.serverNow - t.segmentStartedAt);
		expect(Math.abs(elapsed - 40 * MIN)).toBeLessThan(5_000);

		// A stale version is a conflict, a start in the future a bad request.
		expect(
			(
				await api(page.request, 'timer.update', {
					version: started.data.timer.version,
					startedAt: start
				})
			).status
		).toBe(409);
		expect(
			(
				await api(page.request, 'timer.update', {
					version: t.version,
					startedAt: Date.now() + 10 * MIN
				})
			).status
		).toBe(400);

		// Paused: the recorded time moves by the shift and it stays paused.
		const paused = await api(page.request, 'timer.pause', { version: t.version });
		const before = paused.data.timer.accumulatedMs;
		const shifted = await api(page.request, 'timer.update', {
			version: paused.data.timer.version,
			startedAt: earlier - 5 * MIN
		});
		expect(shifted.status).toBe(200);
		expect(shifted.data.timer.state).toBe('paused');
		expect(shifted.data.timer.accumulatedMs).toBe(before + 5 * MIN);
		// As if it had been paused for 35 minutes: 10 minutes recorded since a
		// start 45 minutes ago. A start one minute ago would leave less than
		// nothing — refused.
		await sql('update active_timers set accumulated_ms = $1 where user_id = $2', [
			10 * MIN,
			'u-kai'
		]);
		const tooLate = await api(page.request, 'timer.update', {
			version: shifted.data.timer.version,
			startedAt: Date.now() - MIN
		});
		expect(tooLate.status).toBe(400);

		// Stop books everything set on the timer.
		const stopped = await api(page.request, 'timer.stop', {
			version: shifted.data.timer.version
		});
		expect(stopped.status).toBe(200);
		const entry = stopped.data.entry;
		expect(entry.startedAt).toBe(earlier - 5 * MIN);
		expect(entry.description).toBe('Nachgetragen');
		expect(entry.billable).toBe(false);
		expect(entry.durationSec).toBe(10 * 60);
		await api(page.request, 'entries.delete', { id: entry.id });
	});

	test('attendance: clock in once, history and calendar', async ({ page }) => {
		// The Stempeluhr is the clock of the clock mode (specs/012).
		await login(page, SEED.clock);
		const first = await api(page.request, 'attendance.clockIn', { type: 'work' });
		expect(first.status).toBe(200);
		const second = await api(page.request, 'attendance.clockIn', { type: 'work' });
		expect(second.status).toBe(409);

		const out = await api(page.request, 'attendance.clockOut', {
			id: first.data.id
		});
		expect(out.status).toBe(200);

		const now = new Date();
		const month = await api(page.request, 'attendance.calendarMonth', {
			year: now.getFullYear(),
			month: now.getMonth() + 1
		});
		expect(month.status).toBe(200);
		expect(month.data.days.length).toBeGreaterThanOrEqual(28);

		const history = await api(page.request, 'attendance.history', {
			from: Date.now() - 7 * 86400_000,
			to: Date.now()
		});
		expect(history.status).toBe(200);
		expect(Array.isArray(history.data.days)).toBe(true);
	});

	test('attendance: absence days balance, totals agree (specs/010 US1)', async ({ page }) => {
		// Week of Monday 1 March 2027, no holidays in the e2e database.
		const day = (d: number) => new Date(2027, 2, d);
		const key = (d: Date) =>
			`${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
		const BASE = 8 * 3600; // 40 h over five days

		await login(page, SEED.orgadmin);
		expect(
			(
				await api(page.request, 'worktime.upsertContract', {
					userId: 'u-finn',
					validFrom: '2027-03-01',
					weeklyHoursTarget: 40,
					note: 'US1-Test'
				})
			).status
		).toBe(200);
		expect(
			(
				await api(page.request, 'worktime.addHoliday', {
					date: '2027-03-05',
					note: 'Halber Tag (Test)',
					halfDay: true
				})
			).status
		).toBe(200);

		// Clock records count in the clock mode: finn (specs/012). A run before
		// left its days: one leave per day (specs/010 phase 3).
		await sql(
			`delete from leaves where user_id = 'u-finn' and date_from between '2027-02-28' and '2027-04-01'`
		);
		await sql(
			`delete from work_absences where user_id = 'u-finn' and date between '2027-02-28' and '2027-04-01'`
		);
		// Leave recorded by the admin is approved at once (specs/010 D8); a
		// member's own would be a request that does not cover the day yet.
		for (const [date, halfStart] of [
			['2027-03-01', false],
			['2027-03-02', true]
		] as const) {
			const r = await api(page.request, 'leave.create', {
				from: date,
				to: date,
				halfStart,
				userId: 'u-finn'
			});
			expect(r.status).toBe(200);
			expect(r.data.status).toBe('approved');
		}
		await page.context().clearCookies();
		await login(page, SEED.clock);
		for (const [date, type, halfDay] of [
			['2027-03-03', 'sick', false],
			['2027-03-04', 'other', false]
		] as const) {
			const r = await api(page.request, 'attendance.addAbsence', {
				date,
				type,
				halfDay
			});
			expect(r.status).toBe(200);
		}
		// Four hours of work on the half day of leave and on the half holiday.
		for (const d of [2, 5]) {
			const start = new Date(2027, 2, d, 8, 0).getTime();
			await sql(
				`insert into attendance_records (id, user_id, org_id, date, type, clocked_in, clocked_out, note, unresolved, created_at, updated_at)
				 values ($1, 'u-finn', 'org-demo', $2, 'work', $3, $4, '', false, $3, $3)
				 on conflict (id) do nothing`,
				[`att-us1-${d}`, day(d), start, start + 4 * 3600_000]
			);
		}

		const month = await api(page.request, 'attendance.calendarMonth', {
			year: 2027,
			month: 3
		});
		expect(month.status).toBe(200);
		type Day = {
			date: string;
			targetSec: number;
			creditSec: number;
			actualSec: number;
			saldoSec: number;
		};
		const byKey = new Map<string, Day>(
			(month.data.days as Day[]).map((d) => [key(new Date(d.date)), d])
		);
		const at = (d: number) => byKey.get(key(day(d)))!;

		// Full leave: the target stays and is covered.
		expect(at(1)).toMatchObject({ targetSec: BASE, creditSec: BASE, actualSec: 0, saldoSec: 0 });
		// Half leave plus half a day of work.
		expect(at(2)).toMatchObject({
			targetSec: BASE,
			creditSec: BASE / 2,
			actualSec: BASE / 2,
			saldoSec: 0
		});
		expect(at(3)).toMatchObject({ targetSec: BASE, creditSec: BASE, saldoSec: 0 });
		expect(at(4)).toMatchObject({ targetSec: BASE, creditSec: BASE, saldoSec: 0 });
		// A half holiday halves the target.
		expect(at(5)).toMatchObject({
			targetSec: BASE / 2,
			creditSec: 0,
			actualSec: BASE / 2,
			saldoSec: 0
		});
		// An ordinary working day without work.
		expect(at(8)).toMatchObject({ targetSec: BASE, creditSec: 0, saldoSec: -BASE });

		// The week: balance = actual + credit − target, the target still to work = actual.
		const week = [1, 2, 3, 4, 5].map(at);
		const sum = (f: (d: Day) => number) => week.reduce((s, d) => s + f(d), 0);
		expect(sum((d) => d.saldoSec)).toBe(0);
		expect(sum((d) => d.saldoSec)).toBe(
			sum((d) => d.actualSec) + sum((d) => d.creditSec) - sum((d) => d.targetSec)
		);
		expect(sum((d) => d.targetSec - d.creditSec)).toBe(sum((d) => d.actualSec));
	});

	test('contracts are kept by admins in team organisations (specs/010 D9)', async ({ page }) => {
		await login(page, SEED.orgadmin);
		const created = await api(page.request, 'worktime.upsertContract', {
			userId: 'u-kai',
			validFrom: '2033-01-01',
			weeklyHoursTarget: 32,
			leaveDaysPerYear: 24,
			workDays: [4, 1, 2, 3],
			employer: 'Wird ignoriert',
			note: 'D9-Test'
		});
		expect(created.status).toBe(200);
		const list = await api(page.request, 'worktime.contractsForUser', {
			userId: 'u-kai'
		});
		expect(list.data.find((c: { id: string }) => c.id === created.data.id)).toMatchObject({
			leaveDaysPerYear: 24,
			workDays: [1, 2, 3, 4],
			// The employer is only kept in personal organisations.
			employer: ''
		});

		await page.context().clearCookies();
		await login(page, SEED.member);
		const own = await api(page.request, 'worktime.upsertContract', {
			validFrom: '2033-02-01',
			weeklyHoursTarget: 40
		});
		expect(own.status).toBe(403);
		const remove = await api(page.request, 'worktime.deleteContract', {
			id: created.data.id
		});
		expect(remove.status).toBe(403);
		// Members read their own balance, not others'; accounts and special days are the admins'.
		expect((await api(page.request, 'leave.balance', { year: 2033 })).status).toBe(200);
		expect(
			(await api(page.request, 'leave.balance', { year: 2033, userId: 'u-nora' })).status
		).toBe(403);
		expect(
			(
				await api(page.request, 'leave.setYear', {
					userId: 'u-kai',
					year: 2033,
					overrideDays: 99
				})
			).status
		).toBe(403);
		expect((await api(page.request, 'worktime.specialDays.list')).status).toBe(403);
		expect(
			(
				await api(page.request, 'worktime.specialDays.add', {
					kind: 'closure',
					dateFrom: '2033-12-27'
				})
			).status
		).toBe(403);

		await page.context().clearCookies();
		await login(page, SEED.orgadmin);
		expect(
			(await api(page.request, 'worktime.deleteContract', { id: created.data.id })).status
		).toBe(200);
	});

	test('leave balance: employer change with leave granted before (R10), joining in May (R2)', async ({
		browser
	}) => {
		const { page, email } = await register(browser, 'Urlaub');
		const [me] = await sql('select id, org_id from users where email = $1', [email]);

		// A personal organisation: the owner keeps the contracts (D9), with employers.
		for (const row of [
			{ validFrom: '2031-01-01', leaveDaysPerYear: 30, employer: 'Firma A' },
			{ validFrom: '2031-07-01', leaveDaysPerYear: 24, employer: 'Firma B' }
		]) {
			const r = await api(page.request, 'worktime.upsertContract', {
				...row,
				weeklyHoursTarget: 40
			});
			expect(r.status).toBe(200);
		}
		// 15 days at A: Monday 3 to Friday 21 February 2031.
		await sql(
			`insert into leaves (id, org_id, user_id, date_from, date_to, status, created_at, updated_at)
			 values ($1, $2, $3, $4, $5, 'approved', 0, 0)`,
			[`lv-r10-${me.id}`, me.org_id, me.id, new Date(2031, 1, 3), new Date(2031, 1, 21)]
		);
		const days = await api(page.request, 'leave.days', {
			from: '2031-02-01',
			to: '2031-02-28'
		});
		expect(days.status).toBe(200);
		const leaveDays = (days.data.days as { cost: { leave: number } }[]).reduce(
			(s, d) => s + d.cost.leave,
			0
		);
		expect(leaveDays).toBe(15);

		// What A granted, from A's leave certificate (§ 6).
		const adj = await api(page.request, 'leave.addAdjustment', {
			userId: me.id,
			year: 2031,
			kind: 'previous_employer',
			days: 15,
			date: '2031-07-01',
			note: 'Urlaubsbescheinigung Firma A'
		});
		expect(adj.status).toBe(200);

		const balance = await api(page.request, 'leave.balance', { year: 2031 });
		expect(balance.status).toBe(200);
		const [a, b] = balance.data.entitlement.employments;
		expect(a).toMatchObject({ employer: 'Firma A', rule: 'twelfths', days: 15, owed: 15 });
		expect(b).toMatchObject({ employer: 'Firma B', rule: 'full', days: 24, owed: 9 });
		expect(balance.data).toMatchObject({ entitlementDays: 24, planned: 15, available: 9 });

		// R2 in a second account: joins on 1 May with 30 days — the full year.
		const second = await register(browser, 'Mai');
		await api(second.page.request, 'worktime.upsertContract', {
			validFrom: '2031-05-01',
			weeklyHoursTarget: 40,
			leaveDaysPerYear: 30
		});
		const may = await api(second.page.request, 'leave.balance', { year: 2031 });
		expect(may.data.entitlement.employments[0]).toMatchObject({ rule: 'full', days: 30 });
		expect(may.data.available).toBe(30);
		// No contract in 2030: no leave account.
		const before = await api(second.page.request, 'leave.balance', { year: 2030 });
		expect(before.data.hasAccount).toBe(false);
	});

	test('special days: a closure beyond the balance goes negative (R12), half days halve the target', async ({
		page
	}) => {
		const BASE = 8 * 3600;
		await login(page, SEED.orgadmin);
		const contract = await api(page.request, 'worktime.upsertContract', {
			userId: 'u-kai',
			validFrom: '2031-01-01',
			weeklyHoursTarget: 40,
			leaveDaysPerYear: 30
		});
		expect(contract.status).toBe(200);
		// One day left in 2031.
		expect(
			(
				await api(page.request, 'leave.setYear', {
					userId: 'u-kai',
					year: 2031,
					overrideDays: 1,
					overrideNote: 'R12-Test'
				})
			).status
		).toBe(200);
		// Closure Monday 29 to Wednesday 31 December 2031; Christmas Eve a half day every year.
		const closure = await api(page.request, 'worktime.specialDays.add', {
			kind: 'closure',
			dateFrom: '2031-12-29',
			dateTo: '2031-12-31',
			note: 'Betriebsurlaub'
		});
		expect(closure.status).toBe(200);
		const eve = await api(page.request, 'worktime.specialDays.add', {
			kind: 'holiday',
			halfDay: true,
			yearly: true,
			dateFrom: '2031-12-24',
			note: 'Heiligabend'
		});
		expect(eve.status).toBe(200);
		const listed = await api(page.request, 'worktime.specialDays.list');
		expect(listed.data.map((d: { id: string }) => d.id)).toEqual(
			expect.arrayContaining([closure.data.id, eve.data.id])
		);
		// A yearly special day is one day only.
		expect(
			(
				await api(page.request, 'worktime.specialDays.add', {
					kind: 'holiday',
					yearly: true,
					dateFrom: '2031-12-24',
					dateTo: '2031-12-26'
				})
			).status
		).toBe(400);

		const balance = await api(page.request, 'leave.balance', {
			year: 2031,
			userId: 'u-kai'
		});
		expect(balance.data).toMatchObject({
			entitlementDays: 1,
			override: { days: 1, note: 'R12-Test' },
			closureDays: 3,
			available: -2
		});
		// The person and the admins hear of the negative balance, once (D6, FR-015).
		const notices = (await sql(
			`select user_id, type, data from notifications where dedupe_key = $1 order by type`,
			[`leave-negative:${closure.data.id}:u-kai:2031`]
		)) as { user_id: string; type: string; data: { days: number; name?: string } }[];
		expect(notices.find((n) => n.user_id === 'u-kai')).toMatchObject({
			type: 'leave.negativeBalance',
			data: { days: 2, year: 2031 }
		});
		expect(notices.find((n) => n.type === 'leave.memberNegativeBalance')?.data.name).toContain(
			'Kai'
		);

		await page.context().clearCookies();
		await login(page, SEED.member);
		const month = await api(page.request, 'attendance.calendarMonth', {
			year: 2031,
			month: 12
		});
		type Day = {
			date: string;
			targetSec: number;
			creditSec: number;
			saldoSec: number;
			absence: { kind?: string } | null;
		};
		const at = (d: number) =>
			(month.data.days as Day[]).find((x) => new Date(x.date).getDate() === d)!;
		expect(at(24)).toMatchObject({ targetSec: BASE / 2 });
		expect(at(29)).toMatchObject({ targetSec: BASE, creditSec: BASE, saldoSec: 0 });
		expect(at(29).absence?.kind).toBe('closure');

		await page.context().clearCookies();
		await login(page, SEED.orgadmin);
		for (const id of [closure.data.id, eve.data.id]) {
			expect((await api(page.request, 'worktime.specialDays.delete', { id })).status).toBe(200);
		}
		// Deleting the closure is its whole undo (D6).
		const after = await api(page.request, 'leave.balance', {
			year: 2031,
			userId: 'u-kai'
		});
		expect(after.data).toMatchObject({ closureDays: 0, available: 1 });
		await api(page.request, 'leave.setYear', {
			userId: 'u-kai',
			year: 2031,
			overrideDays: null
		});
		await api(page.request, 'worktime.deleteContract', { id: contract.data.id });
	});

	test('permissions: member vs. orgadmin vs. superadmin procedures', async ({ page }) => {
		await login(page, SEED.member);
		const asMember = await api(page.request, 'worktime.contractsForUser', {
			userId: 'u-nora'
		});
		expect(asMember.status).toBe(403);
		const preview = await api(page.request, 'holidays.preview', { regionId: 'DE' });
		expect(preview.status).toBe(403);
		// Screenshots are disabled for the demo org.
		const shots = await api(page.request, 'screenshots.list');
		expect(shots.status).toBe(403);

		await page.context().clearCookies();
		await login(page, SEED.orgadmin);
		const asAdmin = await api(page.request, 'worktime.contractsForUser', {
			userId: 'u-kai'
		});
		expect(asAdmin.status).toBe(200);
		const docs = await api(page.request, 'documents.list', { entryId: 'e-1' });
		expect(docs.status).toBe(200);
	});

	test('attendance and calendar pages render their data', async ({ page }) => {
		// The clock mode shows the Stempeluhr buttons on the attendance page (specs/012).
		await login(page, SEED.clock);
		// The month of attendance; the calendar opens on the week since specs/009.
		await page.goto('/calendar?view=month');
		await expect(page.locator('.kalender-summary')).toBeVisible({ timeout: 10_000 });
		await page.goto('/calendar');
		await expect(page.getByTestId('calendar-week')).toBeVisible({ timeout: 10_000 });
		await page.goto('/attendance');
		// Label depends on today's state (an earlier test clocked in and out).
		await expect(
			page.getByRole('button', { name: /^(Einstempeln|Weitere Session)$/ }).first()
		).toBeVisible();
	});
});

/**
 * Working time and task timer as one flow (specs/012): switching without a
 * gap, undo, run segments, the working day per recording mode, modes and
 * models with their permissions.
 */
test.describe('tRPC API — working time (specs/012)', () => {
	const MIN = 60_000;
	type Entry = { id: string; projectId: string; startedAt: number; durationSec: number };

	/** Stops a timer left by another test and deletes what it booked. */
	async function idle(request: import('@playwright/test').APIRequestContext) {
		const t = await api(request, 'timer.get');
		if (!t.data?.timer) return;
		const stopped = await api(request, 'timer.stop', {
			version: t.data.timer.version
		});
		for (const e of (stopped.data?.entries ?? []) as Entry[]) {
			await api(request, 'entries.delete', { id: e.id });
		}
	}

	async function remove(request: import('@playwright/test').APIRequestContext, ids: string[]) {
		for (const id of ids) await api(request, 'entries.delete', { id });
	}

	test('switch books the running task where the next one starts; undo restores it', async ({
		page
	}) => {
		await login(page, SEED.member);
		await idle(page.request);
		const booked: string[] = [];
		const start = Date.now() - 30 * MIN;
		const started = await api(page.request, 'timer.start', {
			projectId: 'p-7211',
			description: 'A-Switch',
			startedAt: start
		});
		expect(started.status).toBe(200);

		const switched = await api(page.request, 'timer.switch', {
			version: started.data.timer.version,
			projectId: 'p-6510',
			description: 'B-Switch'
		});
		expect(switched.status).toBe(200);
		const [a] = switched.data.entries as (Entry & { description: string })[];
		booked.push(a.id);
		expect(switched.data.entries).toHaveLength(1);
		expect(a).toMatchObject({ projectId: 'p-7211', startedAt: start, description: 'A-Switch' });
		// The entries touch exactly (FR-002, SC-001).
		expect(a.startedAt + a.durationSec * 1000).toBe(switched.data.timer.startedAt);
		expect(Math.abs(a.durationSec - 30 * 60)).toBeLessThan(5);
		expect(switched.data.timer).toMatchObject({
			projectId: 'p-6510',
			description: 'B-Switch',
			state: 'running'
		});

		// A stale version is a conflict: nothing is booked twice.
		const stale = await api(page.request, 'timer.switch', {
			version: started.data.timer.version,
			projectId: 'p-5512'
		});
		expect(stale.status).toBe(409);

		// The running project: no booking, the details are an edit, and undo is gone.
		const same = await api(page.request, 'timer.switch', {
			version: switched.data.timer.version,
			projectId: 'p-6510',
			description: 'B2'
		});
		expect(same.status).toBe(200);
		expect(same.data.entries).toHaveLength(0);
		expect(same.data.timer.description).toBe('B2');
		expect(
			(
				await api(page.request, 'timer.undoSwitch', {
					version: same.data.timer.version
				})
			).status
		).toBe(409);

		// Switch and take it back: the previous timer runs again from its start.
		// (A task shorter than a second books nothing, hence the wait.)
		await page.waitForTimeout(1_200);
		const second = await api(page.request, 'timer.switch', {
			version: same.data.timer.version,
			projectId: 'p-7211',
			description: 'C-Switch'
		});
		const secondEntry = (second.data.entries as Entry[])[0];
		const undone = await api(page.request, 'timer.undoSwitch', {
			version: second.data.timer.version
		});
		expect(undone.status).toBe(200);
		expect(undone.data.timer).toMatchObject({
			projectId: 'p-6510',
			description: 'B2',
			startedAt: switched.data.timer.startedAt,
			state: 'running'
		});
		expect(await sql('select id from time_entries where id = $1', [secondEntry.id])).toHaveLength(
			0
		);

		// Undo after the booked entry was edited: refused, the entry stays.
		const third = await api(page.request, 'timer.switch', {
			version: undone.data.timer.version,
			projectId: 'p-7211'
		});
		const thirdEntry = (third.data.entries as Entry[])[0];
		booked.push(thirdEntry.id);
		await api(page.request, 'entries.update', {
			id: thirdEntry.id,
			description: 'Geändert'
		});
		expect(
			(
				await api(page.request, 'timer.undoSwitch', {
					version: third.data.timer.version
				})
			).status
		).toBe(409);

		// Undo after the window: refused.
		await page.waitForTimeout(1_200);
		const fourth = await api(page.request, 'timer.switch', {
			version: third.data.timer.version,
			projectId: 'p-6510'
		});
		booked.push(...(fourth.data.entries as Entry[]).map((e) => e.id));
		const [{ undo }] = await sql(`select undo from active_timers where user_id = $1`, ['u-kai']);
		await sql(`update active_timers set undo = $2::jsonb where user_id = $1`, [
			'u-kai',
			JSON.stringify({ ...undo, until: 0 })
		]);
		expect(
			(
				await api(page.request, 'timer.undoSwitch', {
					version: fourth.data.timer.version
				})
			).status
		).toBe(409);

		await idle(page.request);
		await remove(page.request, booked);
	});

	test('run segments: a pause stays a gap; two parallel switches book once', async ({ page }) => {
		await login(page, SEED.member);
		await idle(page.request);
		const now = Date.now();
		const started = await api(page.request, 'timer.start', {
			projectId: 'p-7211',
			description: 'Segmente',
			startedAt: now - 60 * MIN
		});
		expect(started.status).toBe(200);
		// Ran 60 → 40 minutes ago, paused since.
		await sql(
			`update active_timers set state = 'paused', segment_started_at = null, accumulated_ms = $2,
			 segments = $3::jsonb, version = version + 1
			 where user_id = $1`,
			['u-kai', 20 * MIN, JSON.stringify([[now - 60 * MIN, now - 40 * MIN]])]
		);
		let t = (await api(page.request, 'timer.get')).data.timer;

		// A start after the first pause has no place in the segments.
		const tooLate = await api(page.request, 'timer.update', {
			version: t.version,
			startedAt: now - 30 * MIN
		});
		expect(tooLate.status).toBe(400);
		expect(tooLate.error?.message).toContain('ersten Pause');
		const earlier = await api(page.request, 'timer.update', {
			version: t.version,
			startedAt: now - 70 * MIN
		});
		expect(earlier.status).toBe(200);
		expect(earlier.data.timer.accumulatedMs).toBe(30 * MIN);

		t = (await api(page.request, 'timer.resume', { version: earlier.data.timer.version })).data
			.timer;
		await page.waitForTimeout(1_300);
		const stopped = await api(page.request, 'timer.stop', { version: t.version });
		expect(stopped.status).toBe(200);
		const entries = stopped.data.entries as Entry[];
		expect(entries).toHaveLength(2);
		expect(entries[0]).toMatchObject({ startedAt: now - 70 * MIN, durationSec: 30 * 60 });
		// The pause is a gap between the two entries; `entry` is the last one.
		expect(entries[1].startedAt).toBeGreaterThan(now - 40 * MIN);
		expect(stopped.data.entry.id).toBe(entries[1].id);
		await remove(
			page.request,
			entries.map((e) => e.id)
		);

		// Two devices switch at the same moment with the same version.
		const race = await api(page.request, 'timer.start', {
			projectId: 'p-7211',
			description: 'Race',
			startedAt: Date.now() - 10 * MIN
		});
		const results = await Promise.all(
			['p-6510', 'p-5512'].map((projectId) =>
				api(page.request, 'timer.switch', {
					version: race.data.timer.version,
					projectId
				})
			)
		);
		expect(results.map((r) => r.status).sort()).toEqual([200, 409]);
		const raced = await sql(
			`select id from time_entries where user_id = 'u-kai' and description = 'Race'`
		);
		expect(raced).toHaveLength(1);
		await idle(page.request);
		await remove(
			page.request,
			raced.map((r: { id: string }) => r.id)
		);
	});

	test('entries mode: the day comes from the entries; clocking in is refused', async ({ page }) => {
		const at = (d: number, h: number, m = 0) => new Date(2027, 3, d, h, m).getTime();
		await login(page, SEED.orgadmin);
		const contract = await api(page.request, 'worktime.upsertContract', {
			userId: 'u-kai',
			validFrom: '2027-04-05',
			weeklyHoursTarget: 40,
			note: '012-Test'
		});
		expect(contract.status).toBe(200);
		// Recorded by the admin: approved at once (specs/010 D8).
		await sql(
			`delete from leaves where user_id = 'u-kai' and date_from between '2027-04-05' and '2027-04-07'`
		);
		const leave = await api(page.request, 'leave.create', {
			from: '2027-04-06',
			to: '2027-04-06',
			userId: 'u-kai'
		});
		expect(leave.status).toBe(200);

		await page.context().clearCookies();
		await login(page, SEED.member);
		const ids: string[] = [];
		for (const [start, minutes] of [
			[at(5, 8), 240],
			[at(5, 12, 30), 240],
			// Overlaps the first: counts once (FR-007).
			[at(5, 10), 60],
			// Seven hours with a 20-minute gap: the break is too short (FR-010).
			[at(7, 8), 210],
			[at(7, 11, 50), 210]
		] as const) {
			const r = await api(page.request, 'entries.create', {
				projectId: 'p-7211',
				startedAt: start,
				durationSec: minutes * 60,
				description: '012-Tag'
			});
			expect(r.status).toBe(200);
			ids.push(r.data.id);
		}

		const month = await api(page.request, 'attendance.calendarMonth', {
			year: 2027,
			month: 4
		});
		expect(month.status).toBe(200);
		type Day = {
			date: string;
			mode: string;
			modeSource: string;
			modelName: string | null;
			actualSec: number;
			targetSec: number;
			creditSec: number;
			saldoSec: number;
			breakSec: number;
			firstStart: number | null;
			lastEnd: number | null;
			hints: string[];
		};
		const byDay = new Map<number, Day>(
			(month.data.days as Day[]).map((d) => [new Date(d.date).getDate(), d])
		);
		expect(byDay.get(5)).toMatchObject({
			mode: 'entries',
			modeSource: 'model',
			modelName: 'Entwicklung',
			actualSec: 8 * 3600,
			breakSec: 30 * 60,
			firstStart: at(5, 8),
			lastEnd: at(5, 16, 30),
			targetSec: 8 * 3600,
			saldoSec: 0,
			hints: []
		});
		// Leave counts as in the Stempeluhr (FR-009).
		expect(byDay.get(6)).toMatchObject({ targetSec: 8 * 3600, creditSec: 8 * 3600, saldoSec: 0 });
		expect(byDay.get(7)!.hints).toContain('break');

		const clockIn = await api(page.request, 'attendance.clockIn', { type: 'work' });
		expect(clockIn.status).toBe(409);
		expect(clockIn.error?.message).toContain('Zeiteinträgen');
		const today = await api(page.request, 'attendance.today');
		expect(today.status).toBe(200);
		expect(today.data.day.mode).toBe('entries');

		await remove(page.request, ids);
		await page.context().clearCookies();
		await login(page, SEED.orgadmin);
		await api(page.request, 'attendance.deleteAbsence', { id: leave.data.id });
		await api(page.request, 'worktime.deleteContract', { id: contract.data.id });
	});

	test('clock mode: clocking out books the running task; projects over presence', async ({
		page
	}) => {
		await login(page, SEED.clock);
		await idle(page.request);
		const open = await sql(
			`select id from attendance_records where user_id = 'u-finn' and clocked_out is null`
		);
		for (const r of open as { id: string }[]) {
			await api(page.request, 'attendance.clockOut', { id: r.id });
		}
		const clockIn = await api(page.request, 'attendance.clockIn', { type: 'work' });
		expect(clockIn.status).toBe(200);
		await api(page.request, 'timer.start', {
			projectId: 'p-6890',
			description: 'Werkstatt-Aufgabe',
			startedAt: Date.now() - 5 * MIN
		});
		const out = await api(page.request, 'attendance.clockOut', {
			id: clockIn.data.id
		});
		expect(out.status).toBe(200);
		const [task] = out.data.entries as Entry[];
		expect(out.data.entries).toHaveLength(1);
		expect(Math.abs(task.startedAt + task.durationSec * 1000 - out.data.clockedOut)).toBeLessThan(
			1000
		);
		expect((await api(page.request, 'timer.get')).data.timer).toBeNull();

		// 7 hours present, 7:30 booked on projects: a hint, nothing changed (FR-020).
		const day = new Date(2027, 3, 14);
		await sql(
			`insert into attendance_records (id, user_id, org_id, date, type, clocked_in, clocked_out, note, unresolved, created_at, updated_at)
			 values ('att-012-over', 'u-finn', 'org-demo', $1, 'work', $2, $3, '', false, $2, $2)
			 on conflict (id) do nothing`,
			[day, new Date(2027, 3, 14, 8).getTime(), new Date(2027, 3, 14, 15).getTime()]
		);
		const entry = await api(page.request, 'entries.create', {
			projectId: 'p-6890',
			startedAt: new Date(2027, 3, 14, 8).getTime(),
			durationSec: 450 * 60,
			description: '012-Projekte'
		});
		const month = await api(page.request, 'attendance.calendarMonth', {
			year: 2027,
			month: 4
		});
		const d14 = (
			month.data.days as {
				date: string;
				mode: string;
				actualSec: number;
				entriesSec: number;
				hints: string[];
			}[]
		).find((d) => new Date(d.date).getDate() === 14)!;
		expect(d14).toMatchObject({ mode: 'clock', actualSec: 7 * 3600, entriesSec: 450 * 60 });
		expect(d14.hints).toContain('projectsOverPresence');

		await remove(page.request, [task.id, entry.data.id]);
		await sql(`delete from attendance_records where id = 'att-012-over'`);
	});

	test('modes, models and contract defaults with their permissions', async ({ page, browser }) => {
		await login(page, SEED.orgadmin);
		const list = await api(page.request, 'worktime.models.list');
		expect(list.status).toBe(200);
		const byName = new Map(
			(list.data as { name: string; mode: string; people: number }[]).map((m) => [m.name, m])
		);
		expect(byName.get('Entwicklung')).toMatchObject({ mode: 'entries', people: 3 });
		expect(byName.get('Werkstatt')).toMatchObject({ mode: 'clock', people: 1 });

		const created = await api(page.request, 'worktime.models.create', {
			name: 'Testmodell',
			mode: 'clock',
			weeklyHours: 30
		});
		expect(created.status).toBe(200);
		const modelId = created.data.id as string;
		expect(
			(
				await api(page.request, 'worktime.models.create', {
					name: 'testmodell',
					mode: 'entries'
				})
			).status
		).toBe(409);
		expect(
			(
				await api(page.request, 'worktime.models.update', {
					id: modelId,
					weeklyHours: 32,
					leaveDays: 27
				})
			).status
		).toBe(200);
		// A model keeps at least one mode row.
		const modes = (await api(page.request, 'worktime.models.list')).data.find(
			(m: { id: string }) => m.id === modelId
		).modes as { id: string }[];
		expect(
			(await api(page.request, 'worktime.models.deleteMode', { id: modes[0].id })).status
		).toBe(409);

		// Mira from 2031 in the new model: defaults come from it.
		const assigned = await api(page.request, 'worktime.recording.setPerson', {
			userId: 'u-mira',
			validFrom: '2031-01-01',
			modelId,
			mode: null
		});
		expect(assigned.status).toBe(200);
		const defaults = await api(page.request, 'worktime.contractDefaults', {
			userId: 'u-mira',
			validFrom: '2031-02-01'
		});
		expect(defaults.data).toMatchObject({ weeklyHours: 32, leaveDays: 27, source: 'model' });
		const mira = await api(page.request, 'worktime.recording.get', { userId: 'u-mira' });
		expect(mira.data.today).toMatchObject({
			mode: 'entries',
			source: 'model',
			modelName: 'Entwicklung'
		});
		expect(mira.data.person.some((r: { id: string }) => r.id === assigned.data.id)).toBe(true);

		// A model in use cannot be deleted.
		const blocked = await api(page.request, 'worktime.models.delete', { id: modelId });
		expect(blocked.status).toBe(409);
		expect(blocked.error?.message).toContain('Noch 1 Personen');
		await api(page.request, 'worktime.recording.deletePerson', {
			id: assigned.data.id
		});
		expect((await api(page.request, 'worktime.models.delete', { id: modelId })).status).toBe(200);

		// Admins read a member's days, members do not (R13).
		const range = { from: Date.now() - 7 * 86400_000, to: Date.now() };
		expect(
			(await api(page.request, 'attendance.history', { ...range, userId: 'u-kai' })).status
		).toBe(200);
		expect(
			(await api(page.request, 'attendance.history', { ...range, userId: 'u-nope' })).status
		).toBe(403);

		await page.context().clearCookies();
		await login(page, SEED.member);
		for (const [path, input] of [
			['worktime.recording.setDefault', { validFrom: '2031-01-01', mode: 'clock' }],
			[
				'worktime.recording.setPerson',
				{ userId: 'u-kai', validFrom: '2031-01-01', modelId: null, mode: 'clock' }
			],
			['worktime.models.create', { name: 'Nicht erlaubt', mode: 'clock' }]
		] as const) {
			expect((await api(page.request, path, input)).status).toBe(403);
		}
		expect((await api(page.request, 'worktime.recording.get', { userId: 'u-mira' })).status).toBe(
			403
		);
		expect(
			(await api(page.request, 'attendance.history', { ...range, userId: 'u-mira' })).status
		).toBe(403);

		// A personal organisation: the owner sets the own mode, models do not exist.
		const { page: solo } = await register(browser, 'Modus');
		const own = await api(solo.request, 'worktime.recording.setDefault', {
			validFrom: '2026-01-01',
			mode: 'clock'
		});
		expect(own.status).toBe(200);
		expect(
			(await api(solo.request, 'worktime.models.create', { name: 'X', mode: 'clock' })).status
		).toBe(403);
		expect((await api(solo.request, 'worktime.recording.get')).data.today.mode).toBe('clock');
		await solo.context().close();
	});
});

test.describe('tRPC API — leave planning (specs/010 phase 3)', () => {
	test('the dialog preview counts each day; create, overlap, change, half a day, withdraw (US3)', async ({
		browser
	}) => {
		// 21 December 2037 is a Monday, as in the spec's example for 2026.
		const { page } = await register(browser, 'Urlaub');
		const r = page.request;
		expect(
			(
				await api(r, 'worktime.upsertContract', {
					validFrom: '2037-01-01',
					weeklyHoursTarget: 40,
					leaveDaysPerYear: 30
				})
			).status
		).toBe(200);
		for (const day of [
			{ kind: 'holiday', halfDay: true, yearly: true, dateFrom: '2037-12-24', note: 'Heiligabend' },
			{ kind: 'holiday', yearly: true, dateFrom: '2037-12-25', note: '1. Weihnachtstag' },
			{ kind: 'holiday', yearly: true, dateFrom: '2037-12-26', note: '2. Weihnachtstag' },
			{ kind: 'holiday', halfDay: true, yearly: true, dateFrom: '2037-12-31', note: 'Silvester' },
			{ kind: 'holiday', yearly: true, dateFrom: '2038-01-01', note: 'Neujahr' }
		]) {
			expect((await api(r, 'worktime.specialDays.add', day)).status).toBe(200);
		}

		const range = { from: '2037-12-21', to: '2038-01-01' };
		const preview = await api(r, 'leave.preview', range);
		expect(preview.status).toBe(200);
		type Day = { key: string; cost: number; reason: string; holiday: { name: string } | null };
		const cost = (key: string) => (preview.data.days as Day[]).find((d) => d.key === key)!;
		expect(cost('2037-12-21')).toMatchObject({ cost: 1, reason: 'leave' });
		expect(cost('2037-12-24')).toMatchObject({ cost: 0.5, reason: 'leave' });
		expect(cost('2037-12-25')).toMatchObject({ cost: 0, reason: 'holiday' });
		expect(cost('2037-12-26')).toMatchObject({ cost: 0, reason: 'nonWorkDay' });
		expect(cost('2037-12-31')).toMatchObject({ cost: 0.5 });
		expect(cost('2038-01-01')).toMatchObject({ cost: 0, reason: 'holiday' });
		expect(preview.data.total).toBe(7);
		expect(preview.data.years).toEqual([
			{ year: 2037, cost: 7, hasAccount: true, availableAfter: 23 },
			{ year: 2038, cost: 0, hasAccount: true, availableAfter: 53 }
		]);
		expect(preview.data.overlaps).toEqual([]);

		const created = await api(r, 'leave.create', { ...range, note: 'Weihnachten' });
		expect(created.status).toBe(200);
		const id = created.data.id as string;
		expect((await api(r, 'leave.balance', { year: 2037 })).data).toMatchObject({
			planned: 7,
			available: 23
		});

		// One leave per day; a period without a working day is not leave (scenario 4).
		const overlap = await api(r, 'leave.create', {
			from: '2037-12-30',
			to: '2037-12-31'
		});
		expect(overlap.status).toBe(409);
		const weekend = await api(r, 'leave.create', {
			from: '2038-01-02',
			to: '2038-01-03'
		});
		expect(weekend.status).toBe(400);
		expect(
			(await api(r, 'leave.preview', { from: '2037-12-30', to: '2037-12-31' })).data.overlaps
		).toHaveLength(1);

		// Changes need the current version.
		const stale = await api(r, 'leave.update', {
			id,
			version: 0,
			from: '2037-12-21',
			to: '2037-12-23'
		});
		expect(stale.status).toBe(409);
		const shorter = await api(r, 'leave.update', {
			id,
			version: 1,
			from: '2037-12-21',
			to: '2037-12-23',
			halfStart: true
		});
		expect(shorter.status).toBe(200);
		expect((await api(r, 'leave.balance', { year: 2037 })).data.available).toBe(27.5);

		// A day inside the range becomes half: the leave splits (scenario 5).
		const half = await api(r, 'leave.halfDay', {
			id,
			version: 2,
			day: '2037-12-22',
			half: true
		});
		expect(half.status).toBe(200);
		const rows = (await api(r, 'leave.list', { from: '2037-12-01', to: '2037-12-31' })).data as {
			id: string;
			from: string;
			to: string;
			halfStart: boolean;
			halfEnd: boolean;
		}[];
		expect(
			rows.map(({ from, to, halfStart, halfEnd }) => ({ from, to, halfStart, halfEnd }))
		).toEqual([
			{ from: '2037-12-21', to: '2037-12-22', halfStart: true, halfEnd: true },
			{ from: '2037-12-23', to: '2037-12-23', halfStart: false, halfEnd: false }
		]);
		expect((await api(r, 'leave.balance', { year: 2037 })).data.available).toBe(28);

		// Sick on a day of leave returns it (FR-012).
		const sick = await api(r, 'attendance.addAbsence', {
			date: '2037-12-23',
			type: 'sick'
		});
		expect(sick.status).toBe(200);
		expect((await api(r, 'leave.balance', { year: 2037 })).data.available).toBe(29);

		// Withdrawn leave gives its days back; the row stays, with its status.
		for (const row of rows) {
			const current = await api(r, 'leave.get', { id: row.id });
			expect(
				(
					await api(r, 'leave.withdraw', {
						id: row.id,
						version: current.data.version
					})
				).status
			).toBe(200);
		}
		expect((await api(r, 'leave.balance', { year: 2037 })).data.available).toBe(30);
		const [stored] = await sql(`select status from leaves where id = $1`, [id]);
		expect(stored.status).toBe('withdrawn');

		// A single day from the attendance page is a one-day leave (D2).
		const single = await api(r, 'attendance.addAbsence', {
			date: '2037-12-28',
			type: 'vacation',
			halfDay: true
		});
		expect(single.status).toBe(200);
		expect(
			(await api(r, 'leave.list', { from: '2037-12-28', to: '2037-12-28' })).data
		).toMatchObject([
			{ id: single.data.id, from: '2037-12-28', to: '2037-12-28', halfStart: true }
		]);
		expect((await api(r, 'attendance.deleteAbsence', { id: single.data.id })).status).toBe(200);
		expect((await api(r, 'leave.list', { from: '2037-12-28', to: '2037-12-28' })).data).toEqual([]);
	});

	test('members record their own future leave; the past and others are for admins (FR-018, FR-023)', async ({
		page
	}) => {
		await sql(
			`delete from leaves where user_id = 'u-kai' and (date_from between '2026-11-09' and '2026-11-11' or date_from between '2037-05-31' and '2037-07-01')`
		);
		await login(page, SEED.orgadmin);
		const contract = await api(page.request, 'worktime.upsertContract', {
			userId: 'u-kai',
			validFrom: '2026-01-01',
			weeklyHoursTarget: 40,
			leaveDaysPerYear: 30
		});
		expect(contract.status).toBe(200);

		await page.context().clearCookies();
		await login(page, SEED.member);
		const past = await api(page.request, 'leave.create', {
			from: '2026-11-10',
			to: '2026-11-10'
		});
		expect(past.status).toBe(403);
		expect(
			(await api(page.request, 'leave.preview', { from: '2026-11-10', to: '2026-11-10' })).data
				.pastLocked
		).toBe(true);
		const foreign = await api(page.request, 'leave.create', {
			from: '2037-06-15',
			to: '2037-06-16',
			userId: 'u-mira'
		});
		expect(foreign.status).toBe(403);
		const future = await api(page.request, 'leave.create', {
			from: '2037-06-15',
			to: '2037-06-16'
		});
		expect(future.status).toBe(200);
		expect(
			(await api(page.request, 'leave.list', { from: '2037-06-01', to: '2037-06-30' })).data
		).toHaveLength(1);

		// The admin records past leave for the member and withdraws it again.
		await page.context().clearCookies();
		await login(page, SEED.orgadmin);
		const byAdmin = await api(page.request, 'leave.create', {
			from: '2026-11-10',
			to: '2026-11-10',
			userId: 'u-kai'
		});
		expect(byAdmin.status).toBe(200);
		for (const id of [byAdmin.data.id, future.data.id]) {
			expect((await api(page.request, 'attendance.deleteAbsence', { id })).status).toBe(200);
		}
		await api(page.request, 'worktime.deleteContract', { id: contract.data.id });
	});
});

test.describe('tRPC API — leave account and year end (specs/010 phase 5)', () => {
	test('§ 6: the new employer deducts what the previous one granted; certificate and payout (R10, D10)', async ({
		browser
	}) => {
		const { page, email } = await register(browser, 'Wechsel');
		const r = page.request;
		const contract = (validFrom: string, employer: string, leaveDaysPerYear: number) =>
			api(r, 'worktime.upsertContract', {
				validFrom,
				weeklyHoursTarget: 40,
				leaveDaysPerYear,
				employer
			});
		expect((await contract('2036-01-01', 'Firma A', 30)).status).toBe(200);
		// 15 working days at employer A.
		expect((await api(r, 'leave.create', { from: '2036-03-03', to: '2036-03-21' })).status).toBe(
			200
		);

		// Before the new row exists, the proposal comes from the own records.
		const proposal = await api(r, 'leave.previousEmployer', { validFrom: '2036-07-01' });
		expect(proposal.status).toBe(200);
		expect(proposal.data).toMatchObject({ year: 2036, proposed: 15, recorded: null });
		expect(proposal.data.employments).toEqual([
			{ employer: 'Firma A', start: '2036-01-01', end: null, granted: 15, paidOut: 0 }
		]);

		expect((await contract('2036-07-01', 'Firma B', 24)).status).toBe(200);
		expect(
			(
				await api(r, 'leave.setPreviousEmployer', {
					validFrom: '2036-07-01',
					days: 15
				})
			).status
		).toBe(200);
		expect(
			(await api(r, 'leave.previousEmployer', { validFrom: '2036-07-01' })).data.recorded
		).toBe(15);

		// A: 6/12 of 30 = 15 · B: 24 − 15 = 9; 15 taken.
		const balance = (await api(r, 'leave.balance', { year: 2036 })).data;
		expect(balance.entitlementDays).toBe(24);
		expect(balance.entitlement.employments.map((e: { owed: number }) => e.owed)).toEqual([15, 9]);
		expect(balance.available).toBe(9);

		// Setting it again replaces it; 0 removes it.
		await api(r, 'leave.setPreviousEmployer', { validFrom: '2036-07-01', days: 10 });
		expect((await api(r, 'leave.balance', { year: 2036 })).data.entitlementDays).toBe(29);
		await api(r, 'leave.setPreviousEmployer', { validFrom: '2036-07-01', days: 15 });

		// The certificate of employer A: granted 15, then 2 paid out at the exit.
		const [{ id: userId }] = await sql(`select id from users where email = $1`, [email]);
		expect(
			(
				await api(r, 'leave.addAdjustment', {
					userId,
					year: 2036,
					kind: 'payout',
					days: -2,
					date: '2036-06-30',
					note: 'Abgeltung'
				})
			).status
		).toBe(200);
		const certificate = await api(r, 'leave.certificate', {
			year: 2036,
			start: '2036-01-01'
		});
		expect(certificate.status).toBe(200);
		expect(certificate.data).toMatchObject({
			year: 2036,
			person: 'Wechsel Test',
			employment: {
				employer: 'Firma A',
				from: '2036-01-01',
				to: '2036-06-30',
				owed: 15,
				granted: 15,
				paidOut: 2
			}
		});
		expect(certificate.data.employments).toHaveLength(2);

		// Members of a team organisation see neither proposal nor certificate.
		const member = await freshPage(browser);
		await login(member, SEED.member);
		expect((await api(member.request, 'leave.certificate', { year: 2036 })).status).toBe(403);
		await member.close();
	});

	test('carry-over reminders: once per milestone, never switched off (D13)', async ({
		page,
		browser
	}) => {
		const { page: person, email } = await register(browser, 'Resturlaub');
		const r = person.request;
		expect(
			(
				await api(r, 'worktime.upsertContract', {
					validFrom: '2035-01-01',
					weeklyHoursTarget: 40,
					leaveDaysPerYear: 30
				})
			).status
		).toBe(200);
		// One day taken in 2035: 29 carry over into 2036, to be taken by 31 March.
		expect((await api(r, 'leave.create', { from: '2035-06-04', to: '2035-06-04' })).status).toBe(
			200
		);
		const balance = (await api(r, 'leave.balance', { year: 2036 })).data;
		expect(balance).toMatchObject({ carryIn: 29, carryUntil: '2036-03-31' });

		const [{ id: userId }] = await sql(`select id from users where email = $1`, [email]);
		const count = async () =>
			(
				await sql(
					`select count(*)::int as n from notifications where user_id = $1 and type = 'reminder.carryover'`,
					[userId]
				)
			)[0].n as number;

		await login(page, SEED.superadmin);
		const run = (at: Date) =>
			api(page.request, 'notifications.runReminders', { now: at.getTime() });
		// 20 January: the January milestone, once however often the job runs.
		expect((await run(new Date(2036, 0, 20, 10))).status).toBe(200);
		expect((await run(new Date(2036, 0, 20, 11))).status).toBe(200);
		expect(await count()).toBe(1);
		// Outside the hours of the day nothing is sent.
		await run(new Date(2036, 1, 16, 6));
		expect(await count()).toBe(1);
		// Two weeks before the deadline: the next one.
		await run(new Date(2036, 2, 18, 10));
		expect(await count()).toBe(2);
		const [latest] = await sql(
			`select data, dedupe_key from notifications where user_id = $1 and type = 'reminder.carryover' order by created_at desc limit 1`,
			[userId]
		);
		expect(latest.dedupe_key).toMatch(/^carryover:.+:2036:deadline$/);
		expect(latest.data).toMatchObject({ days: 29, year: 2035 });
		// After the deadline: nothing more.
		await run(new Date(2036, 3, 2, 10));
		expect(await count()).toBe(2);
	});
});

test.describe('tRPC API — approval and team (specs/010 phase 4)', () => {
	const PEOPLE = ['u-kai', 'u-mira', 'u-nora'];

	/** Contracts for 2038 and no leave left from a run before. */
	async function setup(page: Page) {
		await sql(
			`delete from leaves where user_id = any($1) and date_from between '2038-04-30' and '2038-09-01'`,
			[PEOPLE]
		);
		await sql(
			`delete from work_absences where user_id = any($1) and date between '2038-04-30' and '2038-09-01'`,
			[PEOPLE]
		);
		await login(page, SEED.orgadmin);
		const ids: string[] = [];
		for (const userId of PEOPLE) {
			const c = await api(page.request, 'worktime.upsertContract', {
				userId,
				validFrom: '2038-01-01',
				weeklyHoursTarget: 40,
				leaveDaysPerYear: 30
			});
			expect(c.status).toBe(200);
			ids.push(c.data.id);
		}
		return ids;
	}

	async function cleanup(page: Page, contracts: string[]) {
		await sql(
			`delete from leaves where user_id = any($1) and date_from between '2038-04-30' and '2038-09-01'`,
			[PEOPLE]
		);
		for (const id of contracts) {
			await api(page.request, 'worktime.deleteContract', { id });
		}
	}

	test('a member requests, the admin decides; nobody decides their own (D8, FR-016, FR-018)', async ({
		page,
		browser
	}) => {
		const contracts = await setup(page);
		const kai = await freshPage(browser);
		await login(kai, SEED.member);

		const request = await api(kai.request, 'leave.create', {
			from: '2038-05-03',
			to: '2038-05-07',
			note: 'Familienbesuch'
		});
		expect(request.status).toBe(200);
		expect(request.data.status).toBe('requested');
		const id = request.data.id as string;
		const [notice] = await sql(
			`select type, data, read_at from notifications where user_id = 'u-nora' and dedupe_key = $1`,
			[`leave-request:${id}:v1`]
		);
		expect(notice).toMatchObject({ type: 'leave.requested', read_at: null });
		expect(notice.data).toMatchObject({ name: 'Kai Sample', days: 5 });
		// A request counts as requested, not as taken.
		expect((await api(kai.request, 'leave.balance', { year: 2038 })).data).toMatchObject({
			requested: 5,
			available: 25
		});

		// Members do not decide; a stale version is refused.
		expect((await api(kai.request, 'leave.decide', { id, version: 1, approve: true })).status).toBe(
			403
		);
		expect(
			(await api(page.request, 'leave.decide', { id, version: 0, approve: true })).status
		).toBe(409);
		expect(
			(await api(page.request, 'leave.decide', { id, version: 1, approve: true })).status
		).toBe(200);
		expect((await api(kai.request, 'leave.get', { id })).data.status).toBe('approved');
		const [decided] = await sql(
			`select data from notifications where user_id = 'u-kai' and dedupe_key = $1`,
			[`leave-decided:${id}:v2`]
		);
		expect(decided.data).toMatchObject({ approved: 1, admin: 'Nora Fabel' });
		const [closed] = await sql(
			`select read_at from notifications where user_id = 'u-nora' and dedupe_key = $1`,
			[`leave-request:${id}:v1`]
		);
		expect(closed.read_at).not.toBeNull();
		expect(
			(await api(page.request, 'leave.decide', { id, version: 2, approve: false })).status
		).toBe(409);

		// Changing approved leave sends it back; a decline frees the days.
		const changed = await api(kai.request, 'leave.update', {
			id,
			version: 2,
			from: '2038-05-03',
			to: '2038-05-06'
		});
		expect(changed.data.status).toBe('requested');
		expect(
			(
				await api(page.request, 'leave.decide', {
					id,
					version: 3,
					approve: false,
					note: 'Projektabgabe'
				})
			).status
		).toBe(200);
		const [declined] = await sql(
			`select data from notifications where user_id = 'u-kai' and dedupe_key = $1`,
			[`leave-decided:${id}:v4`]
		);
		expect(declined.data).toMatchObject({ approved: 0, note: 'Projektabgabe' });
		expect(
			(
				await api(kai.request, 'leave.list', {
					from: '2038-05-01',
					to: '2038-05-31',
					includeDeclined: true
				})
			).data
		).toMatchObject([{ status: 'declined', decisionNote: 'Projektabgabe' }]);
		expect((await api(kai.request, 'leave.balance', { year: 2038 })).data.available).toBe(30);

		// The only admin's own leave is approved at once, and never decided by them.
		const own = await api(page.request, 'leave.create', {
			from: '2038-06-01',
			to: '2038-06-02'
		});
		expect(own.data.status).toBe('approved');
		expect(
			(
				await api(page.request, 'leave.decide', {
					id: own.data.id,
					version: 1,
					approve: true
				})
			).status
		).toBe(403);

		// Approved future leave given back: the admins hear of it.
		const again = await api(kai.request, 'leave.create', {
			from: '2038-06-07',
			to: '2038-06-08'
		});
		await api(page.request, 'leave.decide', {
			id: again.data.id,
			version: 1,
			approve: true
		});
		expect(
			(await api(kai.request, 'leave.withdraw', { id: again.data.id, version: 2 })).status
		).toBe(200);
		const [withdrawn] = await sql(
			`select type from notifications where user_id = 'u-nora' and dedupe_key = $1`,
			[`leave-withdrawn:${again.data.id}`]
		);
		expect(withdrawn.type).toBe('leave.withdrawn');

		// Without approval, leave is recorded at once.
		await api(page.request, 'worktime.updateLeaveSettings', { leaveApproval: false });
		try {
			const direct = await api(kai.request, 'leave.create', {
				from: '2038-06-14',
				to: '2038-06-14'
			});
			expect(direct.data.status).toBe('approved');
		} finally {
			await api(page.request, 'worktime.updateLeaveSettings', { leaveApproval: true });
		}

		await kai.close();
		await cleanup(page, contracts);
	});

	test('team view and preview: colleagues on leave, reasons for admins only (FR-017, US5)', async ({
		page,
		browser
	}) => {
		const contracts = await setup(page);
		// Recorded by the admin: approved.
		const leave = await api(page.request, 'leave.create', {
			from: '2038-07-05',
			to: '2038-07-06',
			note: 'Hochzeit',
			userId: 'u-kai'
		});
		expect(leave.data.status).toBe('approved');
		const kai = await freshPage(browser);
		await login(kai, SEED.member);
		expect(
			(
				await api(kai.request, 'attendance.addAbsence', {
					date: '2038-07-08',
					type: 'sick'
				})
			).status
		).toBe(200);

		const mira = await freshPage(browser);
		await login(mira, { email: 'mira@example.com', password: 'password123' });
		const preview = await api(mira.request, 'leave.preview', {
			from: '2038-07-06',
			to: '2038-07-09'
		});
		expect(preview.data.needsApproval).toBe(true);
		expect(preview.data.colleagues).toEqual([
			{ name: 'Kai Sample', from: '2038-07-06', to: '2038-07-06' }
		]);

		const range = { from: '2038-07-01', to: '2038-07-31' };
		type Team = {
			header: { key: string; away: number }[];
			members: { id: string; days: Record<string, { kind: string }> }[];
			leaves: { id: string; note: string }[];
		};
		const asMember = (await api(mira.request, 'leave.team', range)).data as Team;
		const kaiRow = asMember.members.find((m) => m.id === 'u-kai')!;
		expect(kaiRow.days['2038-07-05'].kind).toBe('leave');
		expect(kaiRow.days['2038-07-08'].kind).toBe('away');
		expect(asMember.header.find((h) => h.key === '2038-07-05')!.away).toBe(1);
		expect(asMember.leaves.find((l) => l.id === leave.data.id)!.note).toBe('');

		const asAdmin = (await api(page.request, 'leave.team', range)).data as Team;
		const kaiForAdmin = asAdmin.members.find((m) => m.id === 'u-kai')!;
		expect(kaiForAdmin.days['2038-07-08'].kind).toBe('sick');
		expect(asAdmin.leaves.find((l) => l.id === leave.data.id)!.note).toBe('Hochzeit');

		// A personal organisation has no team view.
		const { page: solo } = await register(browser, 'Allein');
		expect((await api(solo.request, 'leave.team', range)).status).toBe(403);

		await sql(
			`delete from work_absences where user_id = 'u-kai' and date between '2038-07-07' and '2038-07-09'`
		);
		await kai.close();
		await mira.close();
		await cleanup(page, contracts);
	});
});

test.describe('tRPC API — agent bridge (specs/013)', () => {
	const MIN = 60_000;
	type Change = {
		op_id: string;
		kind: string;
		via: string;
		before: { description: string; version: number } | null;
		after: { description: string; version: number } | null;
	};
	const changesOf = (ids: string[]) =>
		sql(
			`select op_id, kind, via, before, after from entry_changes where entry_id = any($1) order by seq`,
			[ids]
		) as Promise<Change[]>;

	test('every entry write is logged with its way and bumps the version (T007)', async ({
		page
	}) => {
		await login(page, SEED.member);
		const created = await api(page.request, 'entries.create', {
			projectId: 'p-7211',
			startedAt: Date.now() - 3 * 60 * MIN,
			durationSec: 1800,
			description: 'Protokoll'
		});
		expect(created.status).toBe(200);
		const id = created.data.id as string;
		// An agent changed it last: the app's next write clears the marker.
		await sql(`update time_entries set agent_via = 'mcp/test' where id = $1`, [id]);

		const listed = await api(page.request, 'entries.list', {
			from: Date.now() - 24 * 60 * MIN,
			to: Date.now() + 60 * MIN
		});
		const row = listed.data.entries.find((e: { id: string }) => e.id === id);
		expect(row).toMatchObject({ version: 1, agentVia: 'mcp/test' });

		const updated = await api(page.request, 'entries.update', {
			id,
			description: 'Protokoll 2',
			version: 1
		});
		expect(updated.status).toBe(200);
		const [after] = await sql(`select version, agent_via from time_entries where id = $1`, [id]);
		expect(after).toEqual({ version: 2, agent_via: null });

		// A stale version is a conflict.
		const stale = await api(page.request, 'entries.update', {
			id,
			description: 'veraltet',
			version: 1
		});
		expect(stale.status).toBe(409);

		expect((await api(page.request, 'entries.delete', { id })).status).toBe(200);
		const changes = await changesOf([id]);
		expect(changes.map((c) => [c.kind, c.via])).toEqual([
			['created', 'app'],
			['updated', 'app'],
			['deleted', 'app']
		]);
		expect(changes[1].before?.description).toBe('Protokoll');
		expect(changes[1].after).toMatchObject({ description: 'Protokoll 2', version: 2 });
		// The tombstone keeps the entry as it was.
		expect(changes[2].before?.description).toBe('Protokoll 2');
		expect(changes[2].after).toBeNull();
		expect(new Set(changes.map((c) => c.op_id)).size).toBe(3);
	});

	test('the timer books and takes back through the log (T007)', async ({ page }) => {
		await login(page, SEED.member);
		const t0 = (await api(page.request, 'timer.get')).data.timer;
		if (t0) {
			const s = await api(page.request, 'timer.stop', { version: t0.version });
			for (const e of s.data?.entries ?? []) {
				await api(page.request, 'entries.delete', { id: e.id });
			}
		}
		const now = Date.now();
		const started = await api(page.request, 'timer.start', {
			projectId: 'p-7211',
			description: 'Log-Timer',
			startedAt: now - 60 * MIN
		});
		expect(started.status).toBe(200);
		// Ran 60 → 40 minutes ago, paused, then runs again.
		await sql(
			`update active_timers set state = 'running', segment_started_at = $2, accumulated_ms = $3,
			 segments = $4::jsonb, version = version + 1
			 where user_id = $1`,
			['u-kai', now - 20 * MIN, 20 * MIN, JSON.stringify([[now - 60 * MIN, now - 40 * MIN]])]
		);
		const t = (await api(page.request, 'timer.get')).data.timer;
		const stopped = await api(page.request, 'timer.stop', { version: t.version });
		expect(stopped.status).toBe(200);
		const ids = (stopped.data.entries as { id: string }[]).map((e) => e.id);
		expect(ids).toHaveLength(2);
		const booked = await changesOf(ids);
		expect(booked.map((c) => [c.kind, c.via])).toEqual([
			['created', 'timer'],
			['created', 'timer']
		]);
		// One booking, one operation.
		expect(booked[0].op_id).toBe(booked[1].op_id);
		for (const id of ids) await api(page.request, 'entries.delete', { id });

		// Switch, then undo: created, then deleted, both by the timer.
		const again = await api(page.request, 'timer.start', {
			projectId: 'p-7211',
			description: 'Switch-Log',
			startedAt: Date.now() - 10 * MIN
		});
		const switched = await api(page.request, 'timer.switch', {
			version: again.data.timer.version,
			projectId: 'p-6510'
		});
		const [a] = switched.data.entries as { id: string }[];
		const undone = await api(page.request, 'timer.undoSwitch', {
			version: switched.data.timer.version
		});
		expect(undone.status).toBe(200);
		expect((await changesOf([a.id])).map((c) => [c.kind, c.via])).toEqual([
			['created', 'timer'],
			['deleted', 'timer']
		]);
		const last = (await api(page.request, 'timer.get')).data.timer;
		const end = await api(page.request, 'timer.stop', { version: last.version });
		for (const e of end.data?.entries ?? []) {
			await api(page.request, 'entries.delete', { id: e.id });
		}
	});

	test('API keys: created once, rules on name, window, rights and count (T018)', async ({
		page,
		browser
	}) => {
		// A team organisation without agent access offers no keys.
		await login(page, SEED.member);
		await sql(`update organizations set agent_access = false where id = 'org-demo'`);
		const options = await api(page.request, 'apiKeys.options');
		expect(options.data.organisations).toEqual([
			{
				id: 'org-demo',
				name: expect.any(String),
				kind: 'team',
				allowed: false,
				ceiling: 14,
				unlimitedAllowed: false,
				masterdataAllowed: false
			}
		]);
		const refused = await api(page.request, 'apiKeys.create', {
			name: 'Team',
			orgId: 'org-demo',
			scopes: ['describe'],
			writeWindowDays: 14,
			expiresInDays: 90
		});
		expect(refused.status).toBe(403);

		// With agent access a member creates one, capped by the ceiling.
		await sql(`update organizations set agent_access = true where id = 'org-demo'`);
		const tooFar = await api(page.request, 'apiKeys.create', {
			name: 'Team',
			orgId: 'org-demo',
			scopes: ['describe'],
			writeWindowDays: 15,
			expiresInDays: 90
		});
		expect(tooFar.status).toBe(400);
		const team = await api(page.request, 'apiKeys.create', {
			name: 'Team',
			orgId: 'org-demo',
			scopes: ['describe'],
			writeWindowDays: 14,
			expiresInDays: 90
		});
		expect(team.status).toBe(200);
		expect(team.data.key).toMatch(/^atk_[0-9a-f]{16}_[A-Za-z0-9_-]{43}$/);
		expect(team.data.prefix).toBe(team.data.key.slice(0, 20));

		// Switched off again: the key stays but is inactive.
		await sql(`update organizations set agent_access = false where id = 'org-demo'`);
		let list = await api(page.request, 'apiKeys.list');
		const teamKey = list.data.find((k: { id: string }) => k.id === team.data.id);
		expect(teamKey).toMatchObject({
			state: 'inactive',
			inactiveReason: 'agentAccess',
			scopes: ['read', 'describe'],
			lastUsedAt: null
		});
		// The secret never comes back.
		expect(JSON.stringify(list.data)).not.toContain(team.data.key);

		// A personal organisation: ceiling 90, read implied, at most 20 active keys.
		const solo = await register(browser, 'Agentin');
		const own = await api(solo.page.request, 'apiKeys.options');
		const personal = own.data.organisations[0];
		expect(personal).toMatchObject({ kind: 'personal', allowed: true, ceiling: 90 });
		const base = {
			orgId: personal.id,
			scopes: [] as string[],
			writeWindowDays: 90,
			expiresInDays: 30
		};
		expect((await api(solo.page.request, 'apiKeys.create', { ...base, name: '' })).status).toBe(
			400
		);
		expect(
			(
				await api(solo.page.request, 'apiKeys.create', {
					...base,
					name: 'x'.repeat(61)
				})
			).status
		).toBe(400);
		expect(
			(
				await api(solo.page.request, 'apiKeys.create', {
					...base,
					name: 'Lang',
					writeWindowDays: 91
				})
			).status
		).toBe(400);
		const ids: string[] = [];
		for (let i = 0; i < 20; i++) {
			const k = await api(solo.page.request, 'apiKeys.create', {
				...base,
				name: `K${i}`
			});
			expect(k.status).toBe(200);
			ids.push(k.data.id);
		}
		const tooMany = await api(solo.page.request, 'apiKeys.create', {
			...base,
			name: 'K20'
		});
		expect(tooMany.status).toBe(409);

		// Update and revoke; another person's key is not found.
		expect(
			(
				await api(solo.page.request, 'apiKeys.update', {
					id: ids[0],
					name: 'Umbenannt',
					scopes: ['describe', 'book'],
					writeWindowDays: 3
				})
			).status
		).toBe(200);
		expect((await api(page.request, 'apiKeys.update', { id: ids[0], name: 'Fremd' })).status).toBe(
			404
		);
		expect((await api(page.request, 'apiKeys.revoke', { id: ids[0] })).status).toBe(404);
		expect((await api(solo.page.request, 'apiKeys.revoke', { id: ids[1] })).status).toBe(200);
		// Revoked keys no longer count; an expired one neither.
		await sql(`update api_keys set expires_at = $2 where id = $1`, [ids[2], Date.now() - MIN]);
		list = await api(solo.page.request, 'apiKeys.list');
		const byId = (id: string) => list.data.find((k: { id: string }) => k.id === id);
		expect(byId(ids[0])).toMatchObject({
			name: 'Umbenannt',
			scopes: ['read', 'describe', 'book'],
			writeWindowDays: 3,
			effectiveWindowDays: 3,
			state: 'active'
		});
		expect(byId(ids[1]).state).toBe('revoked');
		expect(byId(ids[2]).state).toBe('expired');
		// One without an end is asked for in so many words.
		const endless = { ...base, name: 'Neu', expiresInDays: 0 };
		expect((await api(solo.page.request, 'apiKeys.create', endless)).status).toBe(400);
		const never = { ...endless, neverExpires: true };
		expect(
			(await api(solo.page.request, 'apiKeys.create', { ...never, expiresInDays: 30 })).status
		).toBe(400);
		const made = await api(solo.page.request, 'apiKeys.create', never);
		expect(made.status).toBe(200);
		list = await api(solo.page.request, 'apiKeys.list');
		expect(byId(made.data.id).state).toBe('active');
		expect(byId(made.data.id).expiresAt ?? null).toBeNull();
		expect(byId(ids[0]).expiresAt).toBeTruthy();

		// A key of an organisation the person no longer belongs to is inactive.
		await sql(
			`insert into api_keys (id, user_id, org_id, name, lookup, secret_hash, scopes, write_window_days, expires_at, created_at)
			 values ('key-e2e-gone', 'u-kai', $1, 'Weg', 'e2e0000000000001', 'x', '["read"]', 0, $2, $3)`,
			[personal.id, Date.now() + 60 * MIN, Date.now()]
		);
		list = await api(page.request, 'apiKeys.list');
		expect(list.data.find((k: { id: string }) => k.id === 'key-e2e-gone')).toMatchObject({
			state: 'inactive',
			inactiveReason: 'membership'
		});
		await sql(`delete from api_keys where id = 'key-e2e-gone'`);
		await solo.page.close();
	});
});

test.describe('tRPC API — agent reports (specs/014)', () => {
	const RUN = Date.now().toString(36);
	const insert = async (
		id: string,
		number: number,
		values: { userId: string; status?: string; note?: string | null; kind?: string }
	) => {
		const now = Date.now();
		await sql(
			`insert into agent_reports (id, number, kind, title, title_key, text, status, note, closed_at,
			   user_id, key_id, org_id, person_name, org_name, key_name, key_prefix, client, app_version,
			   created_at, last_at)
			 values ($1, $2, $3, $4, $5, 'Text', $6, $7, $8, $9, null, 'org-demo', 'Kai', 'Demo', 'E2E',
			   'atk_0000000000000000', 'mcp/e2e', 'dev', $10, $10)`,
			[
				id,
				number,
				values.kind ?? 'bug',
				`API ${id} ${RUN}`,
				`api ${id} ${RUN}`.toLowerCase(),
				values.status ?? 'open',
				values.note ?? null,
				values.status && values.status !== 'open' ? now : null,
				values.userId,
				now
			]
		);
	};

	test('the superadmin lists, reads, closes, reopens and deletes; others are refused (T014)', async ({
		page,
		browser
	}) => {
		// Numbers from the sequence's far end: a reused database keeps earlier reports.
		const base = 900_000 + Math.floor(Math.random() * 90_000);
		const ids = [`rep-e2e-a-${RUN}`, `rep-e2e-b-${RUN}`, `rep-e2e-c-${RUN}`];
		await insert(ids[0], base, { userId: 'u-kai' });
		await insert(ids[1], base + 1, {
			userId: 'u-kai',
			kind: 'idea',
			status: 'done',
			note: 'Behoben'
		});
		await insert(ids[2], base + 2, { userId: 'u-nora' });

		await login(page, SEED.superadmin);
		const open = await api(page.request, 'agentReports.list', { status: 'open' });
		expect(open.status).toBe(200);
		const openIds = open.data.reports.map((r: { id: string }) => r.id);
		expect(openIds).toEqual(expect.arrayContaining([ids[0], ids[2]]));
		expect(openIds).not.toContain(ids[1]);
		expect(open.data.counts.done).toBeGreaterThanOrEqual(1);
		expect(typeof open.data.forwardConfigured).toBe('boolean');
		const ideas = await api(page.request, 'agentReports.list', {
			status: 'all',
			kind: 'idea'
		});
		expect(ideas.data.reports.every((r: { kind: string }) => r.kind === 'idea')).toBe(true);
		expect(ideas.data.reports.map((r: { id: string }) => r.id)).toContain(ids[1]);

		const detail = await api(page.request, 'agentReports.get', { id: ids[0] });
		expect(detail.status).toBe(200);
		expect(detail.data).toMatchObject({ id: ids[0], number: base, status: 'open', sends: [] });
		expect(detail.data).not.toHaveProperty('titleKey');
		expect(detail.data).not.toHaveProperty('userId');
		expect((await api(page.request, 'agentReports.get', { id: 'rep-missing' })).status).toBe(404);

		// Done with a note, then open again: the note stays, the closer goes.
		const done = await api(page.request, 'agentReports.setStatus', {
			id: ids[0],
			status: 'done',
			note: '  Mit Version 18 behoben  '
		});
		expect(done.status).toBe(200);
		let got = await api(page.request, 'agentReports.get', { id: ids[0] });
		expect(got.data).toMatchObject({
			status: 'done',
			note: 'Mit Version 18 behoben',
			closedBy: 'usr-superadmin'
		});
		expect(got.data.closedAt).toBeGreaterThan(0);
		expect(got.data.closedByName).toBeTruthy();
		expect(
			(
				await api(page.request, 'agentReports.setStatus', {
					id: ids[0],
					status: 'open'
				})
			).status
		).toBe(200);
		got = await api(page.request, 'agentReports.get', { id: ids[0] });
		expect(got.data).toMatchObject({ status: 'open', closedAt: null, closedBy: null });
		expect(
			(
				await api(page.request, 'agentReports.setStatus', {
					id: ids[0],
					status: 'discarded',
					note: 'x'.repeat(2001)
				})
			).status
		).toBe(400);
		expect(
			(
				await api(page.request, 'agentReports.setStatus', {
					id: 'rep-missing',
					status: 'done'
				})
			).status
		).toBe(404);

		// Members and organisation admins see none of it, only their own.
		for (const user of [SEED.member, SEED.orgadmin]) {
			const other = await freshPage(browser);
			await login(other, user);
			for (const [path, input] of [
				['agentReports.list', { status: 'all' }],
				['agentReports.get', { id: ids[0] }],
				['agentReports.setStatus', { id: ids[0], status: 'done' }],
				['agentReports.remove', { id: ids[0] }]
			] as const) {
				expect((await api(other.request, path, input)).status, path).toBe(403);
			}
			await other.close();
		}
		const kai = await freshPage(browser);
		await login(kai, SEED.member);
		const mine = await api(kai.request, 'agentReports.mine');
		expect(mine.status).toBe(200);
		const mineIds = mine.data.reports.map((r: { id: string }) => r.id);
		expect(mineIds).toEqual(expect.arrayContaining([ids[0], ids[1]]));
		expect(mineIds).not.toContain(ids[2]);
		const doneOne = mine.data.reports.find((r: { id: string }) => r.id === ids[1]);
		expect(doneOne.status).toBe('done');
		expect(doneOne).not.toHaveProperty('note');
		await kai.close();

		for (const id of ids) {
			expect((await api(page.request, 'agentReports.remove', { id })).status).toBe(200);
		}
		expect((await api(page.request, 'agentReports.remove', { id: ids[0] })).status).toBe(404);
		expect(await sql(`select id from agent_reports where id = any($1)`, [ids])).toEqual([]);
	});

	test('people report over HTTP: switch, rules, image check, limit, screenshot access, delete (US5, T048)', async ({
		page,
		browser,
		baseURL
	}) => {
		const origin = baseURL!;
		const PNG = Buffer.from(
			'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==',
			'base64'
		);
		await login(page, SEED.superadmin);
		const people = async (on: boolean) => {
			const res = await setPlatform(page.request, { personReportsEnabled: on });
			expect(res.status).toBe(200);
		};
		const finn = await freshPage(browser);
		await login(finn, SEED.clock);
		const kai = await freshPage(browser);
		await login(kai, SEED.member);
		// Earlier runs on a reused database count against Finn's 20 a day.
		await sql(
			`update agent_reports set created_at = created_at - 86400000 where source = 'person' and user_id = 'u-finn'`
		);
		type Part = string | { name: string; mimeType: string; buffer: Buffer };
		const post = (as: Page, multipart: Record<string, Part>) =>
			as.request.post('/api/reports', { multipart, headers: { origin } });
		const base = { kind: 'bug', title: `HTTP ${RUN}`, text: 'Der Kalender springt.' };

		// Off: not there.
		await people(false);
		expect((await post(finn, base)).status()).toBe(404);
		await people(true);

		// Not signed in.
		const anon = await browser.newContext();
		expect(
			(
				await anon.request.post(`${origin}/api/reports`, {
					multipart: base,
					headers: { origin }
				})
			).status()
		).toBe(401);
		await anon.close();

		// Without an image; the page must be a path of the app.
		const plain = await post(finn, { ...base, page: '/calendar?view=month' });
		expect(plain.status()).toBe(200);
		const sent = await plain.json();
		expect(sent).toMatchObject({ ok: true, message: `Gemeldet als #${sent.number}. Danke!` });
		const foreign = await (await post(finn, { ...base, page: 'https://evil.example/x' })).json();
		const rows = await sql(
			`select id, source, page, key_id, key_name, org_name, client, screenshot_type, browser
			   from agent_reports where id = any($1) order by number`,
			[[sent.id, foreign.id]]
		);
		expect(rows[0]).toMatchObject({
			source: 'person',
			page: '/calendar?view=month',
			key_id: null,
			key_name: null,
			client: 'web',
			screenshot_type: null
		});
		expect(rows[0].org_name).toBeTruthy();
		expect(rows[0].browser).toBeTruthy();
		expect(rows[1].page).toBeNull();

		// The rules of agents' reports; the image by its bytes, at most 5 MB.
		const kind = await post(finn, { ...base, kind: 'urgent' });
		expect(kind.status()).toBe(400);
		expect(await kind.json()).toMatchObject({ ok: false, reason: 'invalid' });
		const long = await post(finn, { ...base, title: 'x'.repeat(121) });
		expect(long.status()).toBe(400);
		expect(await long.json()).toMatchObject({ reason: 'invalid', max: 120 });
		const svg = await post(finn, {
			...base,
			screenshot: {
				name: 'x.png',
				mimeType: 'image/png',
				buffer: Buffer.from(
					'<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>'
				)
			}
		});
		expect(svg.status()).toBe(400);
		expect((await svg.json()).message).toBe('Nur PNG, JPEG oder WebP.');
		const big = await post(finn, {
			...base,
			screenshot: {
				name: 'big.png',
				mimeType: 'image/png',
				buffer: Buffer.concat([PNG, Buffer.alloc(5 * 1024 * 1024)])
			}
		});
		expect(big.status()).toBe(413);
		expect(await big.json()).toMatchObject({ ok: false, reason: 'tooLarge' });

		// With an image: the sender and the superadmin get it, nobody else.
		const withShot = await post(finn, {
			...base,
			title: `Mit Bild ${RUN}`,
			screenshot: { name: 'shot.png', mimeType: 'image/png', buffer: PNG }
		});
		expect(withShot.status()).toBe(200);
		const shot = await withShot.json();
		const url = `/api/reports/${shot.id}/screenshot`;
		const own = await finn.request.get(url);
		expect(own.status()).toBe(200);
		expect(own.headers()['content-type']).toBe('image/png');
		expect(Buffer.from(await own.body()).equals(PNG)).toBe(true);
		expect((await page.request.get(url)).status()).toBe(200);
		expect((await kai.request.get(url)).status()).toBe(404);
		expect((await finn.request.get(`/api/reports/${sent.id}/screenshot`)).status()).toBe(404);
		expect((await finn.request.get(`/api/reports/rep-nope/screenshot`)).status()).toBe(404);

		// Finn's own list has both sources' fields; Kai's has none of Finn's.
		const mine = await api(finn.request, 'agentReports.mine');
		expect(mine.data.reports.find((r: { id: string }) => r.id === shot.id)).toMatchObject({
			source: 'person',
			screenshot: true,
			keyName: null
		});
		const kais = await api(kai.request, 'agentReports.mine');
		expect(kais.data.reports.some((r: { id: string }) => r.id === shot.id)).toBe(false);

		// The superadmin's list filters by source.
		const listed = await api(page.request, 'agentReports.list', {
			status: 'all',
			source: 'person'
		});
		expect(listed.data.reports.some((r: { id: string }) => r.id === shot.id)).toBe(true);
		expect(listed.data.reports.every((r: { source: string }) => r.source === 'person')).toBe(true);

		// Deleting the report takes the image with it.
		expect((await api(page.request, 'agentReports.remove', { id: shot.id })).status).toBe(200);
		expect((await page.request.get(url)).status()).toBe(404);

		// 20 a day per person (FR-046).
		await sql(
			`update agent_reports set created_at = created_at - 86400000 where source = 'person' and user_id = 'u-finn'`
		);
		const now = Date.now();
		await sql(
			`insert into agent_reports (id, source, kind, title, title_key, text, user_id, person_name,
			   client, app_version, created_at, last_at)
			 with recursive g (g) as (select 1 union all select g + 1 from g where g < 20)
			 select 'rep-e2e-limit-' || g || '-' || $1, 'person', 'note', 'Limit', 'limit', 'x', 'u-finn',
			   'Finn', 'web', 'dev', $2, $2
			 from g`,
			[RUN, now]
		);
		const limited = await post(finn, base);
		expect(limited.status()).toBe(429);
		expect(await limited.json()).toMatchObject({
			ok: false,
			reason: 'limit',
			limit: 20,
			message: 'Höchstens 20 Meldungen je Person in 24 Stunden.'
		});
		await sql(`delete from agent_reports where id like $1`, [`rep-e2e-limit-%-${RUN}`]);

		await people(false);
		await finn.close();
		await kai.close();
	});
});
