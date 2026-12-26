// Puts the Windows program into a zip with its licence and the notices of
// everything in it, and attaches it to the Gitea release of a tag
// (.gitea/workflows/windows.yml, docu/release.md).
//
//   node scripts/windows-package.mjs pack <program.exe> <folder>   # writes the zip
//   node scripts/windows-package.mjs notices                       # shows only the notices
//   TAG=v0.5.0 node scripts/windows-package.mjs attach <zip>        # needs GITEA_API, GITEA_TOKEN
//
// `pack` needs cargo, the packages in webui/node_modules and `zip`.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { copyFileSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { basename, dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = fileURLToPath(new URL('..', import.meta.url));
const TARGET = 'x86_64-pc-windows-gnu';
const [command, ...args] = process.argv.slice(2);

if (command === 'pack' && args.length === 2) pack(args[0], args[1]);
else if (command === 'notices' && !args.length) process.stdout.write(notices());
else if (command === 'attach' && args.length === 1) await attach(args[0]);
else fail('see the head of the script');

// ── The zip ──────────────────────────────────────────────────────────────────

function pack(program, folder) {
	const version =
		process.env.APP_VERSION ||
		JSON.parse(readFileSync(join(ROOT, 'webui/package.json'), 'utf8')).version;
	// `+` of a version between two releases is no character for a file name.
	const name = `acta-tempus-${version.replace('+', '-')}-windows-x64`;
	const inside = resolve(folder, name);
	rmSync(inside, { recursive: true, force: true });
	mkdirSync(inside, { recursive: true });
	copyFileSync(program, join(inside, 'acta-tempus.exe'));
	const text = (file, content) =>
		writeFileSync(join(inside, file), content.replace(/\r?\n/g, '\r\n'));
	text('LICENSE.txt', readFileSync(join(ROOT, 'LICENSE'), 'utf8'));
	text('THIRD-PARTY-NOTICES.txt', notices());
	text('README.txt', readFileSync(join(ROOT, 'deploy/windows/README.txt'), 'utf8'));

	const zip = `${inside}.zip`;
	rmSync(zip, { force: true });
	execFileSync('zip', ['-9', '-q', '-r', `${name}.zip`, name], {
		cwd: resolve(folder)
	});
	const sum = createHash('sha256').update(readFileSync(zip)).digest('hex');
	writeFileSync(`${zip}.sha256`, `${sum}  ${name}.zip\n`);
	console.log(zip);
}

// ── Notices ──────────────────────────────────────────────────────────────────

/** The texts of the licences of all crates and packages, each text once. */
function notices() {
	const used = [...crates(), ...packages()];
	const without = used.filter((p) => !p.license && !p.texts.length);
	if (without.length) fail(`no licence known: ${without.map((p) => p.name).join(', ')}`);

	const texts = new Map();
	for (const p of used) {
		for (const text of p.texts) texts.set(text, [...(texts.get(text) ?? []), p.name]);
	}
	const list = used.map((p) => `${p.name}: ${p.license ?? 'see its text below'}`);
	const line = '='.repeat(78);
	const blocks = [...texts].map(
		([text, names]) => `${line}\n${names.join('\n')}\n${line}\n\n${text}`
	);
	return `ActaTempus contains the work of others. Thank you.

Crates in the program and packages the web app is built from or with, and
their licences. The texts follow, each one once.

SQLite, sqlite.org: public domain
MinGW-w64 runtime, mingw-w64.org: public domain, ZPL-2.1 and MIT
Rust standard library, rust-lang.org: MIT OR Apache-2.0
${list.join('\n')}

${blocks.join('\n\n')}
`;
}

function crates() {
	const metadata = JSON.parse(
		execFileSync(
			'cargo',
			['metadata', '--format-version', '1', '--locked', '--filter-platform', TARGET],
			{ cwd: join(ROOT, 'backend'), maxBuffer: 1 << 28, encoding: 'utf8' }
		)
	);
	const nodes = new Map(metadata.resolve.nodes.map((n) => [n.id, n]));
	const found = new Set();
	const open = [metadata.packages.find((p) => p.name === 'acta-server').id];
	while (open.length) {
		const id = open.pop();
		if (found.has(id)) continue;
		found.add(id);
		// What only builds or tests is not in the program.
		const inside = nodes.get(id).deps.filter((d) => d.dep_kinds.some((k) => k.kind === null));
		open.push(...inside.map((d) => d.pkg));
	}
	return metadata.packages
		.filter((p) => found.has(p.id) && p.source)
		.map((p) => ({
			name: `${p.name} ${p.version}`,
			license: p.license,
			texts: licenceTexts(dirname(p.manifest_path))
		}))
		.sort((a, b) => a.name.localeCompare(b.name));
}

function packages() {
	const folder = join(ROOT, 'webui');
	const lock = JSON.parse(readFileSync(join(folder, 'package-lock.json'), 'utf8'));
	const found = new Map();
	for (const path of Object.keys(lock.packages).filter(Boolean)) {
		let manifest;
		try {
			manifest = JSON.parse(readFileSync(join(folder, path, 'package.json'), 'utf8'));
		} catch {
			continue; // for another system
		}
		found.set(`${manifest.name} ${manifest.version}`, {
			license: typeof manifest.license === 'string' ? manifest.license : undefined,
			texts: licenceTexts(join(folder, path))
		});
	}
	if (!found.size) fail('webui/node_modules is missing: run `npm ci` in webui/ first');
	return [...found]
		.map(([name, p]) => ({ name, ...p }))
		.sort((a, b) => a.name.localeCompare(b.name));
}

function licenceTexts(folder) {
	return readdirSync(folder, { withFileTypes: true })
		.filter((f) => f.isFile() && /^(licen[cs]e|copying|notice|unlicense)/i.test(f.name))
		.map((f) => readFileSync(join(folder, f.name), 'utf8').replace(/\r\n/g, '\n').trim())
		.filter(Boolean);
}

// ── The release ──────────────────────────────────────────────────────────────

/** Adds the zip and its checksum; a file of that name is replaced. */
async function attach(zip) {
	const { TAG, GITEA_API, GITEA_TOKEN } = process.env;
	if (!TAG || !GITEA_API || !GITEA_TOKEN) fail('TAG, GITEA_API and GITEA_TOKEN are required');
	const gitea = async (path, init = {}) => {
		const res = await fetch(`${GITEA_API}${path}`, {
			...init,
			headers: { Authorization: `token ${GITEA_TOKEN}` },
			signal: AbortSignal.timeout(120e3)
		});
		if (!res.ok) fail(`${path}: HTTP ${res.status} ${(await res.text()).slice(0, 300)}`);
		return res.status === 204 ? null : res.json();
	};
	const release = await gitea(`/releases/tags/${encodeURIComponent(TAG)}`);
	for (const file of [zip, `${zip}.sha256`]) {
		const name = basename(file);
		const old = release.assets?.find((a) => a.name === name);
		if (old)
			await gitea(`/releases/${release.id}/assets/${old.id}`, {
				method: 'DELETE'
			});
		const body = new FormData();
		body.append('attachment', new Blob([readFileSync(file)]), name);
		await gitea(`/releases/${release.id}/assets?name=${encodeURIComponent(name)}`, {
			method: 'POST',
			body
		});
		console.log(`${name} is part of ${release.html_url}`);
	}
}

function fail(message) {
	console.error(`windows-package: ${message}`);
	process.exit(1);
}
