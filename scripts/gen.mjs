// Writes all generated code: `npm run gen` in webui/ (npm puts buf on the
// path). Check in what changes; CI compares.
import { spawnSync } from 'node:child_process';
import { readdirSync } from 'node:fs';

const root = new URL('..', import.meta.url);

function run(command) {
	console.log(`> ${command}`);
	const r = spawnSync(command, { cwd: root, shell: true, stdio: 'inherit' });
	if (r.status !== 0) process.exit(r.status ?? 1);
}

run('buf format -w');
run('buf lint');
run('buf generate');
// Each crate of an area is built from its own file (backend/crates/<area>/<area>.binpb)
// and then needs neither buf nor protoc; a change of one area rebuilds only that one.
for (const area of readdirSync(new URL('proto/acta', root))) {
	run(
		`buf build --path proto/acta/${area}/v1 --as-file-descriptor-set -o backend/crates/${area}/${area}.binpb`
	);
}
