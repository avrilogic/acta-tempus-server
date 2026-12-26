import { sql } from './db';
import { SEED } from './helpers';

/** The program answers before its demo data is written; the first test needs it. */
export default async function seeded() {
	for (let tries = 0; tries < 120; tries++) {
		const found = await sql('select 1 from users where email = $1', [SEED.orgadmin.email]);
		if (found.length > 0) return;
		await new Promise((done) => setTimeout(done, 250));
	}
	throw new Error('The demo data did not appear within 30 seconds');
}
