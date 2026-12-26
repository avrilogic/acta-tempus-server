// Puts the built web app (webui/build) where the program embeds it
// (backend/crates/server/dist): `npm run build:embed` in webui/. The image
// build copies it itself (Dockerfile).
import { cpSync, existsSync, readdirSync, rmSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const from = fileURLToPath(new URL('../webui/build', import.meta.url));
const to = fileURLToPath(new URL('../backend/crates/server/dist', import.meta.url));

if (!existsSync(`${from}/index.html`)) {
	console.error('webui/build is missing: run `npm run build` in webui/ first');
	process.exit(1);
}
// `.gitkeep` is checked in and stays.
for (const name of readdirSync(to)) {
	if (name !== '.gitkeep') rmSync(`${to}/${name}`, { recursive: true });
}
cpSync(from, to, { recursive: true });
