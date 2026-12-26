// The server of the browser tests: empties their database, then runs the built
// program on it. Refuses anything that does not look like a test database, so
// it can never wipe development or production. PostgreSQL, or with
// E2E_DATABASE_URL=sqlite:<folder>/acta_e2e a file (db.ts needs the example `sql`).
import { spawn } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import pg from 'pg';

const url = process.env.DATABASE_URL;
const file = url?.startsWith('sqlite:') ? url.slice('sqlite:'.length) : undefined;
const name = file ? basename(file) : url && new URL(url).pathname.slice(1);
if (!name || !/_(e2e|test)$/.test(name)) {
	console.error(`Refusing to reset "${name}": only *_e2e or *_test databases`);
	process.exit(1);
}

if (file) {
	for (const end of ['', '-wal', '-shm']) rmSync(file + end, { force: true });
} else {
	const client = new pg.Client({ connectionString: url });
	await client.connect();
	await client.query(`
		drop schema if exists public cascade;
		drop schema if exists drizzle cascade;
		create schema public;
	`);
	await client.end();
}

const suffix = process.platform === 'win32' ? '.exe' : '';
const program =
	process.env.ACTA_BIN ??
	fileURLToPath(new URL(`../../backend/target/debug/acta-tempus${suffix}`, import.meta.url));
// What the tests upload goes with the run.
const uploads = mkdtempSync(join(tmpdir(), 'acta-e2e-'));
process.on('exit', () => rmSync(uploads, { recursive: true, force: true }));
const child = spawn(program, ['serve'], {
	stdio: 'inherit',
	env: { STORAGE_PATH: uploads, ...process.env }
});
child.on('error', (e) => {
	console.error(
		`${program}: ${e.message}. Build it first: npm run build:embed, then cargo build in backend/`
	);
	process.exit(1);
});
child.on('exit', (code) => process.exit(code ?? 1));
for (const signal of ['SIGINT', 'SIGTERM']) process.on(signal, () => child.kill());
