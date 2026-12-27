import adapter from '@sveltejs/adapter-static';
import { sveltekit } from '@sveltejs/kit/vite';
import { vitePreprocess } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';
import { readFileSync } from 'node:fs';
import { defineConfig } from 'vitest/config';

// The backend (`cargo run` in backend/); the dev server forwards the API to it.
const backend = process.env.ACTA_BACKEND ?? 'http://localhost:3000';

// The version this build reports ("Was ist neu", reports): the image build
// passes APP_VERSION (`0.2.0` for a tag, `0.2.0+<commit>` for main); without it
// the version in package.json (docu/release.md).
const pkg = JSON.parse(readFileSync(new URL('./package.json', import.meta.url), 'utf8'));
const appVersion = process.env.APP_VERSION || pkg.version;

export default defineConfig({
	plugins: [
		tailwindcss(),
		sveltekit({
			preprocess: vitePreprocess(),
			compilerOptions: {
				// Runes in our own files; libraries as they are.
				runes: ({ filename }) =>
					filename.split(/[/\\]/).includes('node_modules') ? undefined : true,
				experimental: { async: true }
			},
			// A pure SPA: the backend serves build/ and falls back to index.html.
			adapter: adapter({
				pages: 'build',
				assets: 'build',
				fallback: 'index.html',
				precompress: true
			}),
			version: {
				name: appVersion,
				// Pages still open on an old build load anew on their next navigation.
				pollInterval: 60_000
			}
		})
	],
	define: {
		__APP_VERSION__: JSON.stringify(appVersion)
	},
	server: {
		host: true,
		allowedHosts: true,
		port: 54321,
		// CHANGELOG.md of the repository is part of "Was ist neu".
		fs: { allow: ['..'] },
		proxy: {
			'^/(acta\\.|api/|mcp$|\\.well-known/|oauth/|healthz$|readyz$)': {
				target: backend,
				changeOrigin: false
			}
		}
	},
	test: {
		include: ['tests/**/*.test.ts']
	}
});
