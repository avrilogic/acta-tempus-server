import { test, expect, devices } from '@playwright/test';
import { sql } from './db';
import { SEED, api, frameData, login } from './helpers';

/**
 * The timer is server state shared by all devices of a user: start it on the
 * desktop, pause and stop it on the phone — each side follows within 2 s.
 * Against `make cluster` the two devices usually talk to different pods, so
 * this also covers the cross-pod events (Valkey pub/sub).
 */
test('start on the desktop, pause and stop on the phone', async ({ browser }) => {
	const desktopContext = await browser.newContext({
		locale: 'de-DE',
		viewport: { width: 1400, height: 900 }
	});
	const phoneContext = await browser.newContext({ ...devices['Pixel 7'], locale: 'de-DE' });
	const desktop = await desktopContext.newPage();
	const phone = await phoneContext.newPage();
	await login(desktop, SEED.member);
	await login(phone, SEED.member);

	const desktopTimer = desktop.locator('.sw');
	const phoneTimer = phone.locator('.timerHero');
	await expect(desktopTimer).toHaveClass(/idle/);

	// Desktop: pick a project in the top bar and start.
	await desktop.locator('.sw__meta').click();
	await desktop.getByTestId('project-option').first().click();
	await desktop.locator('.sw__btn.primary').click();
	await expect(desktopTimer).toHaveClass(/running/);

	// Phone follows and pauses.
	const pause = phoneTimer.locator('.timerHero__btn.secondary');
	await expect(pause).toBeVisible({ timeout: 2_000 });
	await pause.click();
	await expect(desktopTimer).toHaveClass(/paused/, { timeout: 2_000 });

	// Phone resumes and stops; the stopped time is booked and opens for editing.
	await phoneTimer.locator('.timerHero__btn').first().click();
	await expect(desktopTimer).toHaveClass(/running/, { timeout: 2_000 });
	await phoneTimer.locator('.timerHero__btn.danger').click();
	await expect(phone.getByText('Gestoppte Zeit gebucht')).toBeVisible();
	await expect(desktopTimer).toHaveClass(/idle/, { timeout: 2_000 });

	await desktopContext.close();
	await phoneContext.close();
});

test('discarding a stopped timer deletes the booked entry', async ({ page }) => {
	await login(page, SEED.member);
	const description = `Verworfen ${Date.now()}`;
	const timer = page.locator('.sw');
	await page.locator('.sw__meta').click();
	await page.getByTestId('project-option').first().click();
	await page.locator('.sw__btn.primary').click();
	await expect(timer).toHaveClass(/running/);
	await api(page.request, 'timer.update', {
		version: (await api(page.request, 'timer.get')).data.version,
		description
	});

	// Stop → the time is booked and opens for editing; discard removes it again.
	await page.locator('.sw__btn.danger, .sw__btn[title*="Stopp"]').first().click();
	const dialog = page.locator('.app-dialog');
	await expect(dialog.getByText('Gestoppte Zeit gebucht')).toBeVisible();
	await dialog.getByRole('button', { name: 'Verwerfen' }).click();
	const confirm = page.getByRole('alertdialog');
	await expect(confirm).toContainText('Gestoppte Zeit verwerfen?');
	await confirm.getByRole('button', { name: 'Verwerfen' }).click();
	await expect(dialog).toHaveCount(0);

	await page.reload();
	await expect(page.getByText(description)).toHaveCount(0);
});

test('a switch on the desktop shows on the phone (specs/012 FR-004)', async ({ browser }) => {
	const desktopContext = await browser.newContext({
		locale: 'de-DE',
		viewport: { width: 1400, height: 900 }
	});
	const phoneContext = await browser.newContext({ ...devices['Pixel 7'], locale: 'de-DE' });
	const desktop = await desktopContext.newPage();
	const phone = await phoneContext.newPage();
	await login(desktop, SEED.member);
	await login(phone, SEED.member);

	const current = (await api(desktop.request, 'timer.get')).data.timer;
	if (current) await api(desktop.request, 'timer.stop', { version: current.version });
	await api(desktop.request, 'timer.start', {
		projectId: 'p-7211',
		description: 'Sync-Wechsel'
	});
	await desktop.reload();
	await expect(phone.locator('.timerHero__proj')).toContainText('MES-Anbindung Phase 2', {
		timeout: 3_000
	});

	await desktop.getByTestId('stopwatch-project').click();
	await desktop.getByTestId('project-option').filter({ hasText: 'Cache Optimization' }).click();
	await expect(phone.locator('.timerHero__proj')).toContainText('Cache Optimization', {
		timeout: 2_000
	});

	const after = (await api(desktop.request, 'timer.get')).data.timer;
	const stopped = await api(desktop.request, 'timer.stop', { version: after.version });
	for (const e of stopped.data.entries as { id: string }[]) {
		await api(desktop.request, 'entries.delete', { id: e.id });
	}
	const switched = await sqlEntries();
	for (const id of switched) await api(desktop.request, 'entries.delete', { id });
	await desktopContext.close();
	await phoneContext.close();
});

async function sqlEntries(): Promise<string[]> {
	const { sql } = await import('./db');
	const rows = (await sql(
		`select id from time_entries where user_id = 'u-kai' and description = 'Sync-Wechsel'`
	)) as { id: string }[];
	return rows.map((r) => r.id);
}

/**
 * A deploy ends the live streams properly, which the browser does not take as
 * a reason to reconnect; while the proxy switches it may answer with an error
 * page. The page has to come back from both by itself.
 */
test('the live stream comes back after the server ended it', async ({ page, browser }) => {
	await login(page, SEED.member);
	let streams = 0;
	await page.route('**/acta.entries.v1.LiveService/Events', async (route) => {
		streams++;
		if (streams === 1) {
			// A stream that ends as Connect ends it: one envelope with the end flag.
			const end = Buffer.from('{}');
			const head = Buffer.from([2, 0, 0, 0, end.length]);
			await route.fulfill({
				contentType: 'application/connect+proto',
				body: Buffer.concat([head, end])
			});
		} else if (streams === 2) {
			await route.fulfill({ status: 502, contentType: 'text/html', body: 'Bad Gateway' });
		} else await route.continue();
	});
	const reopened = expect.poll(() => streams, { timeout: 15_000 }).toBeGreaterThanOrEqual(3);
	await page.goto('/');
	await reopened;

	const context = await browser.newContext({ locale: 'de-DE' });
	const other = await context.newPage();
	await login(other, SEED.member);
	const { projects } = await frameData(other.request);
	const started = await api(other.request, 'timer.start', {
		projectId: projects.find((p: { status: string }) => p.status === 'active').id
	});
	expect(started.status).toBe(200);
	try {
		await expect(page.locator('.sw')).toHaveClass(/running/, { timeout: 2_000 });
	} finally {
		await sql(`delete from active_timers where user_id = 'u-kai'`);
	}
	await context.close();
});
