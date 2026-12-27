import { defineConfig, devices } from '@playwright/test';
import { readFileSync } from 'node:fs';

const PORT = 4173;
const BASE_URL = `http://localhost:${PORT}`;
const { version } = JSON.parse(readFileSync(new URL('./package.json', import.meta.url), 'utf8'));

/** Own database from `make deps`, emptied before every run (e2e/server.mjs). */
const DATABASE_URL =
	process.env.E2E_DATABASE_URL ?? 'postgres://acta:acta@localhost:5433/acta_tempus_e2e';

export default defineConfig({
	testDir: './e2e',
	/* Shared DB + sequential seed → run serially for deterministic data. */
	fullyParallel: false,
	workers: 1,
	forbidOnly: !!process.env.CI,
	retries: process.env.CI ? 1 : 0,
	reporter: process.env.CI ? 'github' : 'list',
	use: {
		baseURL: process.env.E2E_BASE_URL ?? BASE_URL,
		/* The suite asserts German UI texts; the app follows Accept-Language. */
		locale: 'de-DE',
		trace: 'on-first-retry',
		screenshot: 'only-on-failure'
	},
	/* E2E_BROWSER_CHANNEL=chrome (or msedge) runs the installed browser instead
	   of Playwright's own build, where that one cannot be downloaded. */
	projects: [
		{
			name: 'chromium',
			use: { ...devices['Desktop Chrome'], channel: process.env.E2E_BROWSER_CHANNEL || undefined }
		}
	],
	globalSetup: process.env.E2E_BASE_URL ? undefined : './e2e/seeded.ts',
	/* E2E_BASE_URL points the suite at an already running deployment
	   (e.g. `make cluster` on :3100) instead of starting the built program. */
	webServer: process.env.E2E_BASE_URL
		? undefined
		: {
				command: 'node e2e/server.mjs',
				url: `${BASE_URL}/readyz`,
				reuseExistingServer: !process.env.CI,
				timeout: 60_000,
				/* Small daily budgets for agents, so e2e/mcp.spec.ts can reach them
				   (specs/013, specs/014), and a fake postgate the tests start on 4199
				   (specs/016). */
				env: {
					DATABASE_URL,
					PORT: String(PORT),
					MIGRATE_ON_START: '1',
					APP_VERSION: version,
					// e2e/door.spec.ts; browsers take every name under localhost for this machine.
					SITE_HOSTS: 'start.localhost',
					// e2e/providers.spec.ts; the provider is e2e/provider.ts.
					ORIGIN: BASE_URL,
					TRUSTED_ORIGINS: `http://app.start.localhost:${PORT}`,
					SECRET_KEY: 'only-for-the-tests-0123456789abcdef',
					OIDC_ISSUER: 'http://localhost:4198',
					OIDC_CLIENT_ID: 'acta',
					OIDC_CLIENT_SECRET: 'geheim',
					OIDC_LABEL: 'Testdienst',
					MCP_WRITES_PER_DAY: '40',
					MCP_REPORTS_PER_DAY: '6',
					POSTGATE_URL: 'http://localhost:4199',
					POSTGATE_KEY: 'pgk_e2e'
				}
			}
});
