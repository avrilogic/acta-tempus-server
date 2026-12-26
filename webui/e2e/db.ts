import { execFile } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import pg from 'pg';

/**
 * Direct access to the e2e database for fixtures the UI cannot create, e.g. a
 * timer that has been running for hours. Same URL as playwright.config.ts.
 */
const url = process.env.E2E_DATABASE_URL ?? 'postgres://acta:acta@localhost:5433/acta_tempus_e2e';
export const ON_SQLITE = url.startsWith('sqlite:');

const suffix = process.platform === 'win32' ? '.exe' : '';
const example = fileURLToPath(
	new URL(`../../backend/target/debug/examples/sql${suffix}`, import.meta.url)
);

/** On SQLite through the port of the program, which knows its words and collations. */
async function sqlite(text: string, values: unknown[]): Promise<pg.QueryResult['rows']> {
	// An instant is its epoch ms there.
	const plain = values.map((v) => (v instanceof Date ? v.getTime() : v));
	const { stdout } = await promisify(execFile)(example, [url, text, JSON.stringify(plain)]);
	return JSON.parse(stdout);
}

/** The statement's word for a day or instant of `timestamptz`, from epoch ms. */
export const instant = (ms: string) => (ON_SQLITE ? ms : `to_timestamp((${ms}) / 1000.0)`);

export async function sql(text: string, values: unknown[] = []) {
	if (ON_SQLITE) return sqlite(text, values);
	const client = new pg.Client({ connectionString: url });
	await client.connect();
	try {
		return (await client.query(text, values)).rows;
	} finally {
		await client.end();
	}
}
