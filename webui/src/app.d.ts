// See https://svelte.dev/docs/kit/types#app.d.ts
declare global {
	/** The app's version, baked in by vite.config.ts (docu/release.md). */
	const __APP_VERSION__: string;

	namespace App {}
}

export {};
