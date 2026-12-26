<!-- A card in the look of the sign-in, for pages outside the app shell
	(join link, no organisation). -->
<script lang="ts">
	import '#lib/assets/display-font.css';
	import type { Snippet } from 'svelte';
	import { i18n } from '#lib/i18n/index.js';

	let { title, children }: { title: string; children: Snippet } = $props();
</script>

<div class="auth-wrap">
	<div class="auth-card">
		<div class="brand">
			<img src="/favicon.svg" alt="" width="30" height="30" />
			<span>{i18n.t('app.name')}</span>
		</div>
		<h2>{title}</h2>
		{@render children()}
	</div>
</div>

<style>
	.auth-wrap {
		--display: 'Schibsted Grotesk', 'Open Sans', system-ui, sans-serif;
		min-height: 100dvh;
		display: flex;
		align-items: center;
		justify-content: center;
		padding: 16px;
		background: #163f6e;
	}

	.auth-card {
		width: 100%;
		max-width: 480px;
		padding: 36px 32px;
		border-radius: 12px;
		background: #fff;
		box-shadow: 0 24px 60px rgba(8, 25, 48, 0.35);
		color: #16202c;
		font-size: 16px;
		line-height: 1.5;
	}

	.brand {
		display: flex;
		align-items: center;
		gap: 10px;
		margin-bottom: 28px;
		font: 700 19px/1.3 var(--display);
	}

	h2 {
		margin: 0 0 16px;
		font: 700 26px/1.2 var(--display);
		letter-spacing: -0.015em;
		overflow-wrap: anywhere;
	}

	.auth-card :global(p) {
		color: inherit;
	}
	.auth-card :global(.muted) {
		color: #46566a;
		font-size: 14px;
	}
	.auth-card :global(.panel) {
		margin: 0 0 16px;
		padding: 12px 14px;
		border: 1px solid #d5dfea;
		border-radius: 8px;
		background: #f3f7fb;
	}
	.auth-card :global(.actions) {
		display: flex;
		flex-direction: column;
		gap: 10px;
		margin-top: 20px;
	}
	.auth-card :global(.actions [data-slot='button']) {
		height: 48px;
		font-size: 16px;
	}
	.auth-card :global(a.link) {
		color: #1a4f8a;
		font-weight: 600;
	}
</style>
