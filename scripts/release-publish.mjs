// Publishes a release (docu/release.md), run by .gitea/workflows/release.yml on a
// tag `v*`:
//
//   1. checks the tag against webui/package.json, CHANGELOG.md (English) and
//      CHANGELOG.de.md (German),
//   2. creates or updates the Gitea release with the version's section of both:
//      English first, then German.
//
//   TAG=v0.2.0 node scripts/release-publish.mjs --dry   # checks and shows, writes nothing
//
// Environment: TAG, GITEA_API (…/api/v1/repos/<owner>/<repo>), GITEA_TOKEN.
import { readFileSync } from 'node:fs';

const dry = process.argv.includes('--dry');
const env = process.env;
const tag = env.TAG ?? '';
if (!/^v\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/.test(tag)) fail(`TAG "${tag}" is not vX.Y.Z[-pre]`);
const version = tag.slice(1);
const prerelease = version.includes('-');

const pkg = JSON.parse(readFileSync('webui/package.json', 'utf8'));
// ── 1. Checks ────────────────────────────────────────────────────────────────
const base = version.split('-')[0];
if (pkg.version !== base) fail(`webui/package.json has ${pkg.version}, the tag says ${version}`);

/** The section of this version in one changelog, with its date. */
function sectionOf(file) {
	const changelog = readFileSync(file, 'utf8').replace(/\r\n/g, '\n');
	const headings = [
		...changelog.matchAll(/^## \[([^\]]+)\](?:\s*[–—-]\s*(\d{4}-\d{2}-\d{2}))?.*$/gm)
	];
	let at = headings.findIndex((h) => h[1] === version);
	if (at < 0 && prerelease)
		at = headings.findIndex((h) => /^(unveröffentlicht|unreleased)$/i.test(h[1]));
	if (at < 0) fail(`${file} has no section "## [${version}]"`);
	if (!prerelease && !headings[at][2]) fail(`"## [${version}]" in ${file} has no date`);
	const text = changelog
		.slice(headings[at].index + headings[at][0].length, headings[at + 1]?.index)
		.trim();
	if (!text) fail(`the section of ${version} in ${file} is empty`);
	return { text, date: headings[at][2] ?? null };
}

const en = sectionOf('CHANGELOG.md');
const de = sectionOf('CHANGELOG.de.md');
if (en.date !== de.date)
	fail(`${version} is dated ${en.date} in CHANGELOG.md, ${de.date} in CHANGELOG.de.md`);
// One text for both languages: a release has a single body.
const notes = `${en.text}\n\n---\n\n**Deutsch**\n\n${de.text}`;

console.log(
	`Release ${tag}${prerelease ? ' (pre-release)' : ''}: ${notes.length} characters of notes.`
);

// ── 2. Gitea release ─────────────────────────────────────────────────────────
async function gitea(path, init = {}) {
	const res = await fetch(`${env.GITEA_API}${path}`, {
		...init,
		headers: { Authorization: `token ${env.GITEA_TOKEN}`, 'Content-Type': 'application/json' },
		signal: AbortSignal.timeout(30e3)
	});
	const text = await res.text();
	return { ok: res.ok, status: res.status, text, json: text ? JSON.parse(text) : null };
}

const release = { tag_name: tag, name: `ActaTempus ${tag}`, body: notes, prerelease };
if (dry) {
	console.log(`[dry] Gitea release "${release.name}":\n${notes}\n`);
} else {
	if (!env.GITEA_API || !env.GITEA_TOKEN) fail('GITEA_API and GITEA_TOKEN are required');
	const found = await gitea(`/releases/tags/${encodeURIComponent(tag)}`);
	const r = found.ok
		? await gitea(`/releases/${found.json.id}`, { method: 'PATCH', body: JSON.stringify(release) })
		: await gitea('/releases', { method: 'POST', body: JSON.stringify(release) });
	if (!r.ok) fail(`Gitea release: HTTP ${r.status} ${r.text.slice(0, 300)}`);
	console.log(`Gitea release ${found.ok ? 'updated' : 'created'}: ${r.json.html_url}`);
}

function fail(message) {
	console.error(`release: ${message}`);
	process.exit(1);
}
