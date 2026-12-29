import { test, expect } from '@playwright/test';
import {
	SEED,
	api,
	frameData,
	freshPage,
	login,
	openNewEntryDialog,
	register,
	settled,
	uploadDocument,
	setPlatform
} from './helpers';
import { sql } from './db';

/**
 * Organisations, invitations, files and notifications
 * (docu/feat/collaboration, acceptance table in 01_spec.md §4). Platform
 * settings are global: every test that changes them restores the defaults.
 */

const PASSWORD = 'password123';

// Several accounts and pages per test; the dev server compiles on first use.
test.describe.configure({ timeout: 90_000 });

const file = (name: string, mimeType: string, body: string | Buffer) => ({
	name,
	mimeType,
	buffer: typeof body === 'string' ? Buffer.from(body) : body
});

test.describe('Platform settings', () => {
	test('only platform admins read and change them (P1)', async ({ browser }) => {
		for (const who of [SEED.member, SEED.orgadmin]) {
			const page = await freshPage(browser);
			await login(page, who);
			await page.goto('/admin/settings');
			await expect(page.getByText('Superadmin access required')).toBeVisible();
			expect((await setPlatform(page.request)).status).toBe(403);
		}
	});

	test('uploads off and a size limit refuse uploads; files stay readable (P2–P4)', async ({
		page,
		browser,
		baseURL
	}) => {
		const origin = baseURL!;
		const nora = await freshPage(browser);
		await login(nora, SEED.orgadmin);
		const before = await uploadDocument(
			nora.request,
			origin,
			{ projectId: 'p-7211' },
			file('vorher.txt', 'text/plain', 'bleibt')
		);
		expect(before.status).toBe(200);

		await login(page, SEED.superadmin);
		try {
			expect((await setPlatform(page.request, { uploadsEnabled: false })).status).toBe(200);
			const refused = await uploadDocument(
				nora.request,
				origin,
				{ projectId: 'p-7211' },
				file('neu.txt', 'text/plain', 'x')
			);
			expect(refused.status).toBe(403);
			expect(refused.body).toContain('deaktiviert');
			// Existing files still download.
			expect((await nora.request.get(`/api/documents/${before.json!.id}`)).status()).toBe(200);
			// The entry dialog explains instead of offering a drop zone.
			await nora.goto('/');
			await settled(nora);
			await openNewEntryDialog(nora);
			await expect(nora.getByTestId('uploads-disabled')).toBeVisible();

			expect((await setPlatform(page.request, { uploadMaxMb: 1 })).status).toBe(200);
			const big = await uploadDocument(
				nora.request,
				origin,
				{ projectId: 'p-7211' },
				file('gross.bin', 'application/octet-stream', Buffer.alloc(2 * 1024 * 1024))
			);
			expect(big.status).toBe(403);
			expect(big.body).toContain('1 MB');
		} finally {
			await setPlatform(page.request);
		}
	});

	test('invitation-only registration needs an invite (P5)', async ({ page, browser }) => {
		await login(page, SEED.superadmin);
		try {
			expect((await setPlatform(page.request, { registration: 'invite' })).status).toBe(200);
			const guest = await freshPage(browser);
			await guest.goto('/register');
			await expect(guest.getByTestId('registration-closed')).toBeVisible();
			const refused = await api(guest.request, 'signUp.signUp', {
				firstName: 'Zu',
				lastName: 'Gast',
				email: `gast-${Date.now()}@example.com`,
				password: PASSWORD
			});
			expect(refused.status).toBe(403);

			const nora = await freshPage(browser);
			await login(nora, SEED.orgadmin);
			const link = await api(nora.request, 'people.createLink', {
				role: 'member',
				label: 'P5',
				expiresInDays: 1,
				maxUses: 1
			});
			const token = link.data.link.token as string;
			const email = `eingeladen-${Date.now()}@example.com`;
			const joined = await api(guest.request, 'signUp.signUp', {
				inviteToken: token,
				firstName: 'Ein',
				lastName: 'Geladen',
				email,
				password: PASSWORD
			});
			expect(joined.status).toBe(200);
			const data = await frameData(guest.request);
			expect(data.organization.name).toBe('Nordlicht Demo GmbH');
			expect(data.currentUser.role).toBe('member');
		} finally {
			await setPlatform(page.request);
		}
	});
});

test.describe('Several organisations and invitations', () => {
	test('invite, accept, switch, keep data apart, guard switching and the last admin', async ({
		page,
		browser
	}) => {
		const stamp = Date.now();
		const orgName = `Zweite Org ${stamp}`;

		// A solo user becomes org admin of a new team organisation.
		const { page: owner, email: ownerEmail } = await register(browser, 'Olga');
		await login(page, SEED.superadmin);
		expect((await api(page.request, 'admin.createOrg', { name: orgName })).status).toBe(200);
		const { orgs } = (await api(page.request, 'admin.listOrgs')).data;
		const orgId = orgs.find((o: { name: string }) => o.name === orgName).id as string;
		try {
			const added = await api(page.request, 'admin.addOrgMember', {
				orgId: orgId,
				email: ownerEmail,
				role: 'orgadmin'
			});
			expect(added.status).toBe(200);

			// O3: the user menu lists both and switches.
			await owner.goto('/');
			await settled(owner);
			await expect(async () => {
				await owner.getByTestId('user-menu').click();
				await owner.getByTestId('switch-org').filter({ hasText: orgName }).click({ timeout: 2000 });
				await expect(owner.getByTestId('active-org')).toHaveText(orgName, { timeout: 3000 });
			}).toPass({ timeout: 20_000 });

			// A project in the new organisation.
			const project = await api(owner.request, 'projects.create', {
				title: 'Projekt Zwei',
				status: 'active',
				budgetHours: 0,
				billable: true,
				description: ''
			});
			expect(project.status).toBe(200);
			const ownerLayout = await frameData(owner.request);
			const projectId = ownerLayout.projects.find(
				(p: { title: string }) => p.title === 'Projekt Zwei'
			).id as string;

			// I1/I2: an e-mail invitation for Kai — Mira cannot use it.
			const invite = await api(owner.request, 'people.inviteMember', {
				email: SEED.member.email,
				role: 'member'
			});
			expect(invite.status).toBe(200);
			const token = invite.data.invite.token as string;
			const mira = await freshPage(browser);
			await login(mira, { email: 'mira@example.com', password: PASSWORD });
			const foreign = await api(mira.request, 'invites.accept', { token });
			expect(foreign.error?.message).toBe('wrong-email');

			// Kai sees the invitation in the bell and accepts it there.
			const kai = await freshPage(browser);
			await login(kai, SEED.member);
			await expect(kai.getByTestId('notification-count')).toBeVisible();
			await kai.getByTestId('notification-bell').click();
			const item = kai.getByTestId('notification').filter({ hasText: orgName });
			await item.getByRole('button', { name: 'Annehmen' }).click();
			await expect(kai.getByTestId('active-org')).toHaveText(orgName, { timeout: 10_000 });
			const kaiOrgs = (await frameData(kai.request)).memberships.map(
				(m: { name: string }) => m.name
			);
			expect(kaiOrgs).toEqual(expect.arrayContaining(['Nordlicht Demo GmbH', orgName]));
			// I5: the inviter is told.
			expect((await api(owner.request, 'notifications.unreadCount')).data).toBeGreaterThan(0);

			// O5: an entry in the new organisation is invisible from Nordlicht.
			const entry = await api(kai.request, 'entries.create', {
				projectId,
				durationSec: 600,
				description: 'Zweite-Org-Buchung'
			});
			expect(entry.status).toBe(200);
			const nordlicht = (await frameData(kai.request)).memberships.find(
				(m: { name: string }) => m.name === 'Nordlicht Demo GmbH'
			).orgId as string;
			expect((await api(kai.request, 'account.switchOrg', { orgId: nordlicht })).status).toBe(200);
			const kaiLayout = await frameData(kai.request);
			expect(kaiLayout.organization.name).toBe('Nordlicht Demo GmbH');
			expect(kaiLayout.entries.some((e: { id: string }) => e.id === entry.data.id)).toBe(false);
			expect(kaiLayout.projects.some((p: { id: string }) => p.id === projectId)).toBe(false);
			expect((await api(kai.request, 'entries.delete', { id: entry.data.id })).status).toBe(404);

			// O4: no switching while the stopwatch runs.
			const started = await api(kai.request, 'timer.start', { projectId: 'p-7211' });
			expect(started.status).toBe(200);
			const blocked = await api(kai.request, 'account.switchOrg', { orgId });
			expect(blocked.status).toBe(409);
			expect(blocked.error?.message).toContain('Stoppuhr');
			const stopped = await api(kai.request, 'timer.stop', {
				version: started.data.timer.version
			});
			await api(kai.request, 'entries.delete', { id: stopped.data.entry.id });

			// I3/I4: a join link with one use — the first person registers through it,
			// a second use is refused.
			const link = await api(owner.request, 'people.createLink', {
				role: 'member',
				label: 'Einmal',
				expiresInDays: 7,
				maxUses: 1
			});
			const linkToken = link.data.link.token as string;
			const newcomer = await freshPage(browser);
			await newcomer.goto(`/join/${linkToken}`);
			await expect(newcomer.getByTestId('join-details')).toContainText(orgName);
			const registered = await api(newcomer.request, 'signUp.signUp', {
				inviteToken: linkToken,
				firstName: 'Neu',
				lastName: 'Ling',
				email: `neuling-${stamp}@example.com`,
				password: PASSWORD
			});
			expect(registered.status).toBe(200);
			expect((await frameData(newcomer.request)).organization.name).toBe(orgName);
			const second = await api(mira.request, 'invites.accept', { token: linkToken });
			expect(second.error?.message).toBe('used-up');

			// O7: the only org admin cannot leave.
			const leave = await api(owner.request, 'account.leaveOrg', { orgId });
			expect(leave.status).toBe(409);
		} finally {
			await api(page.request, 'admin.deleteOrg', { id: orgId });
		}
	});
});

test.describe('Documents', () => {
	test('a new entry saves with its attachment (D1, D6)', async ({ page }) => {
		await login(page, SEED.orgadmin);
		const description = `Mit Anhang ${Date.now()}`;
		await openNewEntryDialog(page);
		await page.locator('#modal-project').click();
		await page.getByTestId('project-option').first().click();
		await page.locator('#modal-dur-m').fill('15');
		await page.locator('#modal-description').fill(description);
		await page.getByTestId('file-input').setInputFiles({
			name: 'beleg.txt',
			mimeType: 'text/plain',
			buffer: Buffer.from('Beleg')
		});
		await expect(page.getByTestId('pending-file')).toContainText('beleg.txt');
		await page
			.locator('.app-dialog')
			.getByRole('button', { name: 'Speichern', exact: true })
			.click();
		await expect(page.locator('.app-dialog')).toBeHidden({ timeout: 10_000 });

		const { entries } = await frameData(page.request);
		const saved = entries.find((e: { description: string }) => e.description === description);
		expect(saved.documentCount).toBe(1);
		const docs = await api(page.request, 'documents.list', { entryId: saved.id });
		expect(docs.data.map((d: { filename: string }) => d.filename)).toEqual(['beleg.txt']);
	});

	test('members see project documents and their own, not other members’ (D4)', async ({
		browser,
		baseURL
	}) => {
		const origin = baseURL!;
		const kai = await freshPage(browser);
		await login(kai, SEED.member);
		const entry = await api(kai.request, 'entries.create', {
			projectId: 'p-7211',
			durationSec: 300,
			description: 'Kai mit Datei'
		});
		const kaiDoc = await uploadDocument(
			kai.request,
			origin,
			{ entryId: entry.data.id },
			file('kai-privat.txt', 'text/plain', 'nur Kai')
		);
		expect(kaiDoc.status).toBe(200);

		const nora = await freshPage(browser);
		await login(nora, SEED.orgadmin);
		const projectDoc = await uploadDocument(
			nora.request,
			origin,
			{ projectId: 'p-7211' },
			file('projekt.txt', 'text/plain', 'für alle')
		);
		expect(projectDoc.status).toBe(200);
		const mira = await freshPage(browser);
		await login(mira, { email: 'mira@example.com', password: PASSWORD });
		const miraDocs = (await api(mira.request, 'documents.page')).data.documents.map(
			(d: { id: string }) => d.id
		);
		expect(miraDocs).toContain(projectDoc.json!.id);
		expect(miraDocs).not.toContain(kaiDoc.json!.id);
		expect((await mira.request.get(`/api/documents/${kaiDoc.json!.id}`)).status()).toBe(403);
		// Mira cannot attach to Kai's entry either.
		const foreign = await uploadDocument(
			mira.request,
			origin,
			{ entryId: entry.data.id },
			file('x.txt', 'text/plain', 'x')
		);
		expect(foreign.status).toBe(403);

		const noraDocs = (await api(nora.request, 'documents.page')).data.documents.map(
			(d: { id: string }) => d.id
		);
		expect(noraDocs).toEqual(expect.arrayContaining([projectDoc.json!.id, kaiDoc.json!.id]));
	});

	test('uploaded HTML downloads as an attachment in a sandbox (D5)', async ({ page, baseURL }) => {
		await login(page, SEED.orgadmin);
		const evil = await uploadDocument(
			page.request,
			baseURL!,
			{ projectId: 'p-7211' },
			file('evil.html', 'text/html', '<script>alert(1)</script>')
		);
		expect(evil.status).toBe(200);
		const res = await page.request.get(`/api/documents/${evil.json!.id}`);
		const headers = res.headers();
		expect(headers['content-disposition']).toMatch(/^attachment/);
		// Never as HTML: text types are served as plain text.
		expect(headers['content-type']).not.toContain('html');
		expect(headers['x-content-type-options']).toBe('nosniff');
		expect(headers['content-security-policy']).toContain('sandbox');
	});
});

test.describe('Notifications', () => {
	test('an admin edit reaches the owner live; clicking opens the page (N1)', async ({
		page,
		browser
	}) => {
		const kai = await freshPage(browser);
		await login(kai, SEED.member);
		await api(kai.request, 'notifications.markAllRead');
		const entry = await api(kai.request, 'entries.create', {
			projectId: 'p-7211',
			durationSec: 600,
			description: 'Wird geändert'
		});
		await kai.goto('/');
		await settled(kai);

		await login(page, SEED.orgadmin);
		await api(page.request, 'entries.update', {
			id: entry.data.id,
			description: 'Von Nora geändert'
		});

		// Live: no reload needed.
		await expect(kai.getByTestId('notification-count')).toHaveText('1', { timeout: 10_000 });
		await kai.getByTestId('notification-bell').click();
		await kai.getByTestId('notification').filter({ hasText: 'Eintrag geändert' }).first().click();
		await expect(kai).toHaveURL(/\/time/);
		await expect(kai.getByTestId('notification-count')).toBeHidden();
	});

	test('what comes and how; an older client leaves the mails alone (specs/027)', async ({
		page
	}) => {
		await login(page, SEED.member);
		const set = (preferences: object) =>
			api(page.request, 'notifications.setPreferences', { preferences });
		const own = { mailPreset: 'own', mailWays: { team: 'never' } };
		expect((await set({ timerHours: 8, ...own })).status).toBe(200);
		expect((await set({ timerHours: 9, disabled: ['team'] })).status).toBe(200);
		const { preferences, mail } = (await api(page.request, 'notifications.preferences')).data;
		expect(preferences).toMatchObject({ timerHours: 9, disabled: ['team'], ...own });
		expect(preferences.mailWays).toMatchObject({ leave: 'at_once' });
		// Nobody switches off what guards the account.
		const account = { ...own, mailWays: { account: 'never' } };
		expect((await set({ timerHours: 8, ...account })).status).toBe(400);
		expect((await set({ timerHours: 8, disabled: ['account'] })).status).toBe(400);

		// This installation sends no mail, so there is nothing to choose for it.
		expect(mail).toBeNull();
		expect((await api(page.request, 'notifications.sendAddressCode')).status).toBe(409);
		const wrong = await api(page.request, 'notifications.confirmAddress', { code: '1' });
		expect(wrong.status).toBe(400);
		await page.goto('/profile/notifications');
		await expect(page.getByRole('switch', { name: 'Team' })).not.toBeChecked();
		await expect(page.getByTestId('mail-prefs')).toBeHidden();
		await expect(page.getByTestId('mail-team')).toBeHidden();
		await page.getByRole('switch', { name: 'Team' }).click();
		await page.getByRole('button', { name: 'Speichern' }).click();
		await expect(page.getByText('Benachrichtigungen gespeichert.')).toBeVisible();
	});

	test('budget alerts fire once per threshold (N3)', async ({ page }) => {
		await login(page, SEED.orgadmin);
		const title = `Budget ${Date.now()}`;
		await api(page.request, 'projects.create', {
			title,
			status: 'active',
			budgetHours: 1,
			billable: true,
			description: ''
		});
		const projectId = (await frameData(page.request)).projects.find(
			(p: { title: string }) => p.title === title
		).id as string;
		const budgetAlerts = async () =>
			(await api(page.request, 'notifications.list', { limit: 100 })).data.filter(
				(n: { type: string; data: { project: string } }) =>
					n.type === 'budget.threshold' && n.data.project === title
			);

		for (const minutes of [50, 5]) {
			await api(page.request, 'entries.create', {
				projectId,
				durationSec: minutes * 60
			});
		}
		expect(
			(await budgetAlerts()).map((n: { data: { percent: number } }) => n.data.percent)
		).toEqual([80]);
		await api(page.request, 'entries.create', { projectId, durationSec: 10 * 60 });
		expect(
			(await budgetAlerts()).map((n: { data: { percent: number } }) => n.data.percent).sort()
		).toEqual([100, 80]);
	});

	test('a reminder is created once per occasion, however often the job runs (N5)', async ({
		page,
		browser
	}) => {
		const kai = await freshPage(browser);
		await login(kai, SEED.member);
		const started = await api(kai.request, 'timer.start', { projectId: 'p-7211' });
		expect(started.status).toBe(200);
		const nineHoursAgo = Date.now() - 9 * 60 * 60 * 1000;
		await sql(
			'update active_timers set started_at = $1, segment_started_at = $1 where user_id = $2',
			[nineHoursAgo, 'u-kai']
		);
		// Reminders of earlier runs on the same database do not count.
		const since = Date.now();
		try {
			await login(page, SEED.superadmin);
			for (let i = 0; i < 2; i++) {
				expect((await api(page.request, 'notifications.runReminders')).status).toBe(200);
			}
			const reminders = (await api(kai.request, 'notifications.list', { limit: 100 })).data.filter(
				(n: { type: string; createdAt: number }) =>
					n.type === 'reminder.timer' && n.createdAt >= since
			);
			expect(reminders).toHaveLength(1);
		} finally {
			const timer = (await api(kai.request, 'timer.get')).data.timer;
			const stopped = await api(kai.request, 'timer.stop', { version: timer.version });
			await api(kai.request, 'entries.delete', { id: stopped.data.entry.id });
		}
	});
});

test.describe('Settings areas', () => {
	test('organisation settings for org admins only, with tabs (S1)', async ({ page, browser }) => {
		const kai = await freshPage(browser);
		await login(kai, SEED.member);
		await kai.goto('/settings');
		await expect(kai.getByText('Nur Admins können Einstellungen verwalten')).toBeVisible();

		await login(page, SEED.orgadmin);
		await page.goto('/settings');
		await expect(page.getByTestId('tab-members')).toBeVisible();
		await page.getByTestId('tab-members').click();
		await expect(page).toHaveURL(/\/settings\/users/);
		await expect(page.getByTestId('join-links')).toBeVisible();
	});
});
