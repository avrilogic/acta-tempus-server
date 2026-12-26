import { test, expect } from '@playwright/test';
import { SEED, api, freshPage, login, register, settled } from './helpers';
import { sql } from './db';

/**
 * Leave planner in the browser (specs/010). Phase 2: leave days on the
 * contract, the balance card, special days. Phase 3: the leave dialog from a
 * month selection, the day menu, the week's all-day row, the year view.
 * Phase 5: the leave account, § 6 on a new employer, the certificate.
 */

test.describe.configure({ timeout: 90_000 });

/** Working days (Mon–Fri) among 27–31 December of `year`. */
function closureWorkDays(year: number) {
	let n = 0;
	for (let d = 27; d <= 31; d++) {
		const day = new Date(year, 11, d).getDay();
		if (day !== 0 && day !== 6) n++;
	}
	return n;
}

test.describe('Leave planner (specs/010)', () => {
	test('a personal account enters leave days, sees the balance and a closure counting (US2, US4)', async ({
		browser
	}) => {
		const year = new Date().getFullYear();
		const { page } = await register(browser, 'Planer');
		await page.goto('/profile');
		await settled(page);

		const contracts = page.locator('.card', { hasText: 'Arbeitsverträge' });
		await contracts.locator('#contract-date').fill(`${year}-01-01`);
		const leave = contracts.locator('#contract-new-leave');
		// Below the statutory minimum: a warning, saving stays possible (FR-006).
		await leave.fill('18');
		await expect(contracts.getByText('Gesetzlicher Mindesturlaub: 20 Tage')).toBeVisible();
		await leave.fill('30');
		await expect(contracts.getByText('Gesetzlicher Mindesturlaub')).toHaveCount(0);
		await contracts.locator('#contract-new-employer').fill('Muster GmbH');
		await contracts.getByRole('button', { name: 'Hinzufügen' }).click();
		await expect(contracts.locator('tbody tr')).toHaveCount(1);
		await expect(contracts.locator('tbody')).toContainText('Muster GmbH');

		const balance = page.getByTestId('leave-balance');
		await expect(balance).toContainText('Anspruch');
		await expect(page.getByTestId('leave-available')).toHaveText('30');
		await page.getByRole('button', { name: 'So wird gerechnet' }).click();
		await expect(page.getByText('Volles Jahr: 30 Tage')).toBeVisible();

		// The closure between the years from the quick choice (US4).
		const special = page.getByTestId('special-days');
		await special.getByRole('button', { name: 'Betriebsurlaub zwischen den Jahren' }).click();
		await special.getByRole('button', { name: 'Hinzufügen', exact: true }).click();
		await expect(special.locator('li')).toHaveCount(1);
		await expect(special.locator('li')).toContainText('Betriebsurlaub');
		await expect(page.getByTestId('leave-available')).toHaveText(
			String(30 - closureWorkDays(year))
		);
		await expect(page.getByText(`davon Betriebsurlaub: ${closureWorkDays(year)}`)).toBeVisible();

		// Deleting the closure gives the days back (D6).
		await special.getByRole('button', { name: 'Löschen' }).click();
		await expect(special.locator('li')).toHaveCount(0);
		await expect(page.getByTestId('leave-available')).toHaveText('30');
	});

	test('records leave from a month selection; the day menu, the week and the year show it (US3)', async ({
		browser
	}) => {
		const { page } = await register(browser, 'Kalender');
		expect(
			(
				await api(page.request, 'worktime.upsertContract', {
					validFrom: '2037-01-01',
					weeklyHoursTarget: 40,
					leaveDaysPerYear: 30
				})
			).status
		).toBe(200);

		// The attendance page opens the dialog too.
		await page.goto('/attendance');
		await settled(page);
		await page.getByTestId('attendance-record-leave').click();
		await expect(page.getByTestId('leave-dialog')).toBeVisible();
		await page.keyboard.press('Escape');
		await expect(page.getByTestId('leave-dialog')).toHaveCount(0);

		await page.goto('/calendar?view=month&date=2037-03-01');
		await settled(page);
		const cell = (d: string) =>
			page.locator(`[data-testid="calendar-month-day"][data-date="${d}"]`);
		await expect(page.getByTestId('month-leave-line')).toContainText('30 von 30');

		// Drag from Monday 9 to Friday 13 March.
		const a = (await cell('2037-03-09').boundingBox())!;
		const b = (await cell('2037-03-13').boundingBox())!;
		await page.mouse.move(a.x + a.width / 2, a.y + a.height / 2);
		await page.mouse.down();
		await page.mouse.move(b.x + b.width / 2, b.y + b.height / 2, { steps: 10 });
		await page.mouse.up();
		await expect(page.getByTestId('leave-selection-bar')).toContainText('5 Urlaubstage');
		await page.getByTestId('leave-selection-record').click();

		const total = page.getByTestId('leave-total');
		await expect(total).toContainText('5 Urlaubstage');
		await expect(total).toContainText('danach verfügbar: 25');
		await expect(page.getByTestId('leave-day')).toHaveCount(5);
		await page.getByTestId('range-half-start').click();
		await expect(total).toContainText('4,5 Urlaubstage');
		await page.locator('#leave-note').fill('Skiurlaub');
		await page.getByTestId('leave-save').click();
		await expect(
			page.locator('[data-sonner-toast]').filter({ hasText: 'Urlaub eingetragen' })
		).toBeVisible();
		await expect(page.getByTestId('leave-dialog')).toHaveCount(0);
		await expect(cell('2037-03-09')).toContainText('Urlaub ½');
		await expect(cell('2037-03-10')).toContainText('Urlaub');
		await expect(page.getByTestId('month-leave-line')).toContainText('25,5 von 30');

		// Sick on a day of leave returns it (FR-012).
		await cell('2037-03-11').click({ button: 'right' });
		await page.getByTestId('day-sick').click();
		await expect(
			page.locator('[data-sonner-toast]').filter({ hasText: 'Urlaubstag ist zurückgebucht' })
		).toBeVisible();
		await expect(cell('2037-03-11')).toContainText('Krank');
		await expect(page.getByTestId('month-leave-line')).toContainText('26,5 von 30');

		// The week: an all-day row above the hours.
		await page.goto('/calendar?view=week&date=2037-03-10');
		const allDay = (d: string) =>
			page.locator(`[data-testid="calendar-allday-day"][data-date="${d}"]`);
		await expect(allDay('2037-03-09')).toContainText('Urlaub ½');
		await expect(allDay('2037-03-10')).toContainText('Urlaub');
		await expect(allDay('2037-03-11')).toContainText('Krank');
		await expect(allDay('2037-03-14')).toHaveText('');

		// The year: the days, the balance and the list.
		await page.goto('/calendar?view=year&date=2037-01-01');
		const yearDay = (d: string) =>
			page.locator(`[data-testid="calendar-year-day"][data-date="${d}"]`);
		await expect(yearDay('2037-03-10')).toHaveAttribute('data-kind', 'leave');
		await expect(yearDay('2037-03-11')).toHaveAttribute('data-kind', 'sick');
		await expect(page.getByTestId('leave-available')).toHaveText('26,5');
		const row = page.getByTestId('year-leave-row');
		await expect(row).toContainText('09.03. – 13.03.');
		await expect(row).toContainText('3,5 Urlaubstage');

		// Shift-click a range in the year.
		await yearDay('2037-04-06').click({ modifiers: ['Shift'] });
		await yearDay('2037-04-07').click({ modifiers: ['Shift'] });
		await expect(page.getByTestId('leave-selection-bar')).toContainText('2 Urlaubstage');
		await page
			.getByTestId('leave-selection-bar')
			.getByRole('button', { name: 'Auswahl aufheben' })
			.click();

		// Edit from the list, then withdraw.
		await row.click();
		await expect(page.getByRole('heading', { name: 'Urlaub bearbeiten' })).toBeVisible();
		await expect(page.locator('#leave-note')).toHaveValue('Skiurlaub');
		await page.getByTestId('leave-withdraw').click();
		await expect(
			page.locator('[data-sonner-toast]').filter({ hasText: 'Urlaub zurückgezogen' })
		).toBeVisible();
		await expect(page.getByTestId('year-leave-row')).toHaveCount(0);
		await expect(page.getByTestId('leave-available')).toHaveText('30');
	});

	test('the leave account: entitlement set by hand, a booking, § 6 on a new employer, the certificate (US6)', async ({
		browser
	}) => {
		const year = new Date().getFullYear();
		const { page } = await register(browser, 'Konto');
		expect(
			(
				await api(page.request, 'worktime.upsertContract', {
					validFrom: `${year}-01-01`,
					weeklyHoursTarget: 40,
					leaveDaysPerYear: 30,
					employer: 'Alt GmbH'
				})
			).status
		).toBe(200);
		await page.goto('/profile');
		await settled(page);

		await page.getByTestId('leave-account-own').click();
		const dialog = page.getByTestId('leave-account');
		await expect(dialog.getByTestId('leave-available')).toHaveText('30');

		// The entitlement set by hand, with its reason (FR-005).
		await page.locator('#acc-override').fill('28');
		await page.locator('#acc-override-note').fill('Tarifvertrag');
		await page.getByTestId('acc-override-save').click();
		await expect(dialog.getByTestId('leave-available')).toHaveText('28');

		// A correction, then deleted again.
		await page.locator('#acc-days').fill('2');
		await page.locator('#acc-note').fill('Jubiläum');
		await page.getByTestId('acc-book').click();
		await expect(dialog.getByTestId('acc-booking')).toContainText('Korrektur');
		await expect(dialog.getByTestId('acc-booking')).toContainText('+2');
		await expect(dialog.getByTestId('leave-available')).toHaveText('30');
		await dialog.getByTestId('acc-booking').getByRole('button', { name: 'Löschen' }).click();
		await expect(dialog.getByTestId('acc-booking')).toHaveCount(0);
		await expect(dialog.getByTestId('leave-available')).toHaveText('28');
		const href = await page.getByTestId('acc-certificate').getAttribute('data-href');
		expect(href).toContain(`year=${year}`);
		await page.keyboard.press('Escape');
		await expect(dialog).toHaveCount(0);

		// A new employer inside the year asks for leave granted before (§ 6, FR-020).
		const contracts = page.locator('.card', { hasText: 'Arbeitsverträge' });
		await expect(page.getByTestId('previous-employer')).toHaveCount(0);
		await contracts.locator('#contract-date').fill(`${year}-07-01`);
		await contracts.locator('#contract-new-employer').fill('Neu GmbH');
		await expect(page.getByTestId('previous-employer')).toBeVisible();
		await page.locator('#contract-new-previous').fill('5');
		await contracts.getByRole('button', { name: 'Hinzufügen' }).click();
		await expect(contracts.locator('tbody tr')).toHaveCount(2);
		await expect
			.poll(
				async () =>
					(
						await api(page.request, 'leave.previousEmployer', {
							validFrom: `${year}-07-01`
						})
					).data.recorded
			)
			.toBe(5);

		// The certificate of each employment of the year (§ 6 (2), FR-021).
		await page.goto(href!);
		const certificate = page.getByTestId('certificate');
		await expect(certificate).toContainText('Neu GmbH');
		await expect(page.getByTestId('certificate-period')).toContainText(`01.07.${year}`);
		await page.getByRole('button', { name: /Alt GmbH/ }).click();
		await expect(certificate).toContainText('Alt GmbH');
		await expect(page.getByTestId('certificate-period')).toContainText(`30.06.${year}`);
		await expect(page.getByTestId('certificate-granted')).toHaveText('0');
	});

	test('admins open a member’s leave account from the member list', async ({ page }) => {
		await login(page, SEED.orgadmin);
		await page.goto('/settings/users');
		await settled(page);
		const row = page.getByTestId('member-kai@example.com');
		const dialog = page.getByTestId('leave-account');
		await expect(async () => {
			await row.getByTestId('leave-account-member').click();
			await expect(dialog).toBeVisible({ timeout: 2_000 });
		}).toPass({ timeout: 15_000 });
		await expect(page.getByRole('heading', { name: 'Urlaubskonto von Kai Sample' })).toBeVisible();
	});

	test('a personal account picks its holiday region and its recording mode in the profile', async ({
		browser
	}) => {
		// The regions come from a sync over the internet: one made up for the test.
		await sql(
			`insert into holiday_regions (id, country_code, country_name, subdivision_code, subdivision_name, created_at)
			 values ('test-de-by', 'DE', 'Deutschland (Test)', 'DE-BY', 'Bayern (Test)', 0)
			 on conflict (id) do nothing`
		);
		await sql(
			`insert into imported_holidays (id, region_id, date, name) values
			 ('test-hol-1', 'test-de-by', '2037-12-25', '1. Weihnachtstag'),
			 ('test-hol-2', 'test-de-by', '2037-12-26', '2. Weihnachtstag')
			 on conflict (id) do nothing`
		);
		const { page } = await register(browser, 'Feiertag');
		await api(page.request, 'worktime.upsertContract', {
			validFrom: '2037-01-01',
			weeklyHoursTarget: 40,
			leaveDaysPerYear: 30
		});
		await page.goto('/profile');
		await settled(page);

		await expect(page.getByTestId('recording-settings')).toBeVisible();
		const region = page.getByTestId('holiday-regions').locator('[data-region="test-de-by"]');
		await expect(region).toHaveAttribute('aria-pressed', 'false');
		await region.click();
		await expect(region).toHaveAttribute('aria-pressed', 'true');
		await expect(page.getByTestId('imported-holiday')).toHaveCount(2);
		await expect(page.getByTestId('imported-holidays')).toContainText('25.12.2037');

		// The holiday counts for leave now.
		const preview = await api(page.request, 'leave.preview', {
			from: '2037-12-25',
			to: '2037-12-25'
		});
		expect(preview.data.days[0]).toMatchObject({ reason: 'holiday', cost: 0 });
	});

	test('a member requests leave, the admin approves it in the team view (US5)', async ({
		page,
		browser
	}) => {
		await sql(
			`delete from leaves where user_id = 'u-kai' and date_from between '2038-08-01' and '2038-08-31'`
		);
		await login(page, SEED.orgadmin);
		const contract = await api(page.request, 'worktime.upsertContract', {
			userId: 'u-kai',
			validFrom: '2038-01-01',
			weeklyHoursTarget: 40,
			leaveDaysPerYear: 30
		});
		expect(contract.status).toBe(200);

		// Kai asks for 9 to 13 August.
		const kai = await freshPage(browser);
		await login(kai, SEED.member);
		await kai.goto('/calendar?view=month&date=2038-08-01');
		await settled(kai);
		await kai.getByTestId('calendar-record-leave').click();
		await kai.locator('#leave-from').fill('2038-08-09');
		await kai.locator('#leave-to').fill('2038-08-13');
		await kai.locator('#leave-to').press('Tab');
		await expect(kai.getByTestId('leave-total')).toContainText('5 Urlaubstage');
		await expect(kai.getByTestId('leave-needs-approval')).toBeVisible();
		await expect(kai.getByTestId('leave-save')).toHaveText('Beantragen');
		await kai.getByTestId('leave-save').click();
		await expect(
			kai.locator('[data-sonner-toast]').filter({ hasText: 'Urlaub beantragt' })
		).toBeVisible();
		const cell = kai.locator('[data-testid="calendar-month-day"][data-date="2038-08-10"]');
		await expect(cell).toHaveClass(/kalender-cell--requested/);
		await expect(cell).toContainText('Urlaub (beantragt)');

		// Nora sees the request in the team view and approves it.
		await page.goto('/calendar?view=team&date=2038-08-01');
		await settled(page);
		const kaiRow = page.locator('[data-testid="team-member"][data-user="u-kai"]');
		await expect(kaiRow.locator('[data-date="2038-08-10"]')).toHaveAttribute(
			'data-kind',
			'requested'
		);
		const request = page.getByTestId('team-request').filter({ hasText: 'Kai Sample' });
		await expect(request).toContainText('5 Urlaubstage');
		await request.getByTestId('team-request-open').click();
		await page.getByTestId('leave-approve').click();
		await expect(
			page.locator('[data-sonner-toast]').filter({ hasText: 'Urlaub genehmigt' })
		).toBeVisible();
		await expect(kaiRow.locator('[data-date="2038-08-10"]')).toHaveAttribute('data-kind', 'leave');
		await expect(page.getByTestId('team-request').filter({ hasText: 'Kai Sample' })).toHaveCount(0);

		// Kai's dashboard has the leave card.
		await kai.goto('/');
		await expect(kai.getByTestId('leave-card')).toContainText('Urlaub planen');

		await kai.close();
		await sql(
			`delete from leaves where user_id = 'u-kai' and date_from between '2038-08-01' and '2038-08-31'`
		);
		await api(page.request, 'worktime.deleteContract', { id: contract.data.id });
	});

	test('members see their contracts, admins keep them (D9)', async ({ page }) => {
		await login(page, SEED.member);
		await page.goto('/profile');
		const contracts = page.locator('.card', { hasText: 'Arbeitsverträge' });
		await expect(
			contracts.getByText('Verträge und Urlaubstage pflegt die Verwaltung deiner Organisation.')
		).toBeVisible();
		await expect(contracts.getByText('Neuer Eintrag')).toHaveCount(0);
		await expect(contracts.locator('#contract-date')).toHaveCount(0);
	});
});
