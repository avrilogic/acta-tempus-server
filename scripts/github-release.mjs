// Offers a release of this Gitea on GitHub as well: the same text and the same
// files, nothing is built again. Run by .gitea/workflows/github.yml.
//
//   TAG=v1.2.3 node scripts/github-release.mjs            # publishes
//   TAG=v1.2.3 node scripts/github-release.mjs --draft    # leaves a new one a draft
//   TAG=v1.2.3 node scripts/github-release.mjs --dry      # shows, writes nothing
//
// The release here is the truth, a second run only changes what differs. A new
// release stays a draft until all its files are there. Needs Node 22, git and a
// clone whose `origin` has the tag. Environment:
//
//   TAG, GITEA_API (…/api/v1/repos/<owner>/<repo>), GITEA_TOKEN (a private repo)
//   GH_REPO (<owner>/<repo>), GH_TOKEN (fine-grained, "Contents: write" on it)
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';

const dry = process.argv.includes('--dry');
const asDraft = process.argv.includes('--draft');
const { TAG, GITEA_API, GITEA_TOKEN, GH_REPO, GH_TOKEN } = process.env;
// As GitHub Enterprise has them; the test puts a server of its own here.
const GH_API = process.env.GH_API || 'https://api.github.com';
const GH_SERVER = process.env.GH_SERVER || 'https://github.com';

if (!TAG || !GITEA_API || !GH_REPO) fail('TAG, GITEA_API and GH_REPO are required');
if (!GH_TOKEN && !dry) fail('GH_TOKEN is required');

const source = await gitea(`/releases/tags/${encodeURIComponent(TAG)}`);
if (source.draft) fail(`${TAG} is still a draft in Gitea`);
const files = await download(source.assets ?? []);
const latest = await gitea('/releases/latest', true);

await bringTag();
await bringRelease();

// ── From Gitea ───────────────────────────────────────────────────────────────

async function gitea(path, mayMiss = false) {
	const res = await fetch(`${GITEA_API}${path}`, {
		headers: GITEA_TOKEN ? { Authorization: `token ${GITEA_TOKEN}` } : {},
		signal: AbortSignal.timeout(30e3)
	});
	if (mayMiss && res.status === 404) return null;
	if (!res.ok) fail(`Gitea ${path}: HTTP ${res.status} ${(await res.text()).slice(0, 300)}`);
	return res.json();
}

/** The files of the release, checked against the checksums that are among them. */
async function download(assets) {
	const found = new Map();
	for (const asset of assets) {
		// Gitea names its public address, which a runner beside it may not reach.
		const url = new URL(new URL(asset.browser_download_url).pathname, GITEA_API);
		const res = await fetch(url, {
			headers: GITEA_TOKEN ? { Authorization: `token ${GITEA_TOKEN}` } : {},
			signal: AbortSignal.timeout(600e3)
		});
		if (!res.ok) fail(`${asset.name}: HTTP ${res.status}`);
		const data = Buffer.from(await res.arrayBuffer());
		if (data.length !== asset.size) fail(`${asset.name}: ${data.length} of ${asset.size} bytes`);
		found.set(asset.name, { data, sum: createHash('sha256').update(data).digest('hex') });
	}
	for (const [name, { data }] of found) {
		if (!/(\.sha256|^sha256sums(\.txt)?)$/i.test(name)) continue;
		for (const [, sum, file] of data
			.toString('utf8')
			.matchAll(/^([0-9a-f]{64}) [ *](.+?)\r?$/gim)) {
			if (!found.has(file)) fail(`${name} names ${file}, which the release does not have`);
			if (found.get(file).sum !== sum.toLowerCase()) fail(`${file} is not what ${name} says`);
		}
	}
	return found;
}

// ── To GitHub ────────────────────────────────────────────────────────────────

async function github(method, path, body, headers = {}) {
	const raw = Buffer.isBuffer(body);
	const res = await fetch(path.startsWith('http') ? path : `${GH_API}/repos/${GH_REPO}${path}`, {
		method,
		headers: {
			Accept: 'application/vnd.github+json',
			'X-GitHub-Api-Version': '2026-03-10',
			...(GH_TOKEN ? { Authorization: `Bearer ${GH_TOKEN}` } : {}),
			...headers
		},
		body: raw ? body : body && JSON.stringify(body),
		signal: AbortSignal.timeout(raw ? 600e3 : 30e3)
	});
	const text = await res.text();
	if (res.status === 404 && method === 'GET') return null;
	if (!res.ok) fail(`GitHub ${method} ${path}: HTTP ${res.status} ${text.slice(0, 500)}`);
	return text ? JSON.parse(text) : null;
}

/** The release needs its tag there, and github-code.yml may not have brought it yet. */
async function bringTag() {
	const ref = `refs/tags/${TAG}`;
	// The checkout of a tag makes an annotated one a plain one, and is shallow.
	git(['fetch', '--quiet', '--force', '--depth=2147483647', 'origin', `${ref}:${ref}`]);
	const here = git(['rev-parse', ref]);
	const there = (await github('GET', `/git/ref/tags/${encodeURIComponent(TAG)}`))?.object.sha;
	if (there === here) return console.log(`tag ${TAG}: is there`);
	if (there) fail(`the tag ${TAG} on GitHub is ${there}, here it is ${here}`);
	if (dry) return console.log(`tag ${TAG}: would be pushed`);
	const login = Buffer.from(`x-access-token:${GH_TOKEN}`).toString('base64');
	git(['push', '--quiet', `${GH_SERVER}/${GH_REPO}.git`, ref], {
		// Not as an argument, where every process could read it.
		GIT_CONFIG_COUNT: '1',
		GIT_CONFIG_KEY_0: `http.${GH_SERVER}/.extraheader`,
		GIT_CONFIG_VALUE_0: `Authorization: Basic ${login}`,
		GIT_TERMINAL_PROMPT: '0'
	});
	console.log(`tag ${TAG}: pushed`);
}

async function bringRelease() {
	const text = {
		tag_name: TAG,
		name: source.name || TAG,
		body: source.body ?? '',
		prerelease: source.prerelease
	};
	let release = await findRelease();
	if (dry) {
		console.log(
			`release: ${release ? `is there${release.draft ? ', a draft' : ''}` : 'would be new'}`
		);
	} else {
		release = release
			? await github('PATCH', `/releases/${release.id}`, text)
			: await github('POST', '/releases', { ...text, draft: true });
	}

	for (const [name, { data, sum }] of files) {
		const old = release?.assets.find((a) => a.name === name);
		if (old?.state === 'uploaded' && old.digest === `sha256:${sum}`) {
			console.log(`${name}: is there`);
			continue;
		}
		if (dry) {
			console.log(
				`${name}: would be ${old ? 'replaced' : 'uploaded'}, ${data.length} bytes, sha256 ${sum}`
			);
			continue;
		}
		if (old) await github('DELETE', `/releases/assets/${old.id}`);
		const to = `${release.upload_url.replace(/\{.*$/, '')}?name=${encodeURIComponent(name)}`;
		const made = await github('POST', to, data, { 'Content-Type': 'application/octet-stream' });
		if (made.name !== name) fail(`GitHub calls ${name} "${made.name}": give it a plainer name`);
		if (made.digest && made.digest !== `sha256:${sum}`) fail(`${name} arrived as ${made.digest}`);
		console.log(`${name}: ${old ? 'replaced' : 'uploaded'}, sha256 ${sum}`);
	}
	for (const a of release?.assets ?? []) {
		if (!files.has(a.name)) console.log(`${a.name}: only on GitHub, stays`);
	}
	if (dry) return;

	if (release.draft && asDraft) return console.log(`draft: ${release.html_url}`);
	const isLatest = !source.prerelease && latest?.tag_name === TAG;
	const done = await github('PATCH', `/releases/${release.id}`, {
		draft: false,
		// An older release that is brought later must not become the latest.
		make_latest: String(isLatest)
	});
	console.log(`published${isLatest ? ' as the latest' : ''}: ${done.html_url}`);
}

/** Drafts are only in the list, and GitHub would take a second one for a tag. */
async function findRelease() {
	for (let page = 1; ; page++) {
		const list = (await github('GET', `/releases?per_page=100&page=${page}`)) ?? [];
		const found = list.find((r) => r.tag_name === TAG);
		if (found || list.length < 100) return found;
	}
}

function git(args, env = {}) {
	try {
		return execFileSync('git', args, {
			encoding: 'utf8',
			env: { ...process.env, ...env },
			stdio: ['ignore', 'pipe', 'inherit']
		}).trim();
	} catch {
		fail(`git ${args[0]} failed`);
	}
}

function fail(message) {
	console.error(`github-release: ${message}`);
	process.exit(1);
}
