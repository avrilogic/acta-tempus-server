<!-- The dark card of the login screen, for pages outside the app shell
	(join link, no organisation). -->
<script lang="ts">
	import type { Snippet } from 'svelte';
	import { i18n } from '#lib/i18n/index.js';

	let { title, children }: { title: string; children: Snippet } = $props();
</script>

<div class="auth-wrap">
	<div class="auth-card">
		<div class="brand">
			<img src="/favicon.svg" alt="" width="28" height="28" />
			<span class="name">{i18n.t('app.name')}</span>
			<span class="sub">{i18n.t('app.tagline')}</span>
		</div>
		<h2>{title}</h2>
		{@render children()}
	</div>
</div>

<style>
	:global(body) {
		margin: 0;
		background: #0f0f14;
	}

	.auth-wrap {
		min-height: 100dvh;
		display: flex;
		align-items: center;
		justify-content: center;
		background: #0f0f14;
		padding: 16px;
	}

	.auth-card {
		width: 100%;
		max-width: 420px;
		background: #1a1a24;
		border: 1px solid rgba(255, 255, 255, 0.08);
		border-radius: 12px;
		padding: 36px 32px;
		box-shadow: 0 24px 64px rgba(0, 0, 0, 0.5);
		color: rgba(255, 255, 255, 0.85);
		font-size: 14px;
		line-height: 1.55;
	}

	.brand {
		display: flex;
		align-items: center;
		gap: 8px;
		margin-bottom: 28px;
	}
	.brand .name {
		font-size: 18px;
		font-weight: 700;
		color: #fff;
		letter-spacing: -0.02em;
	}
	.brand .sub {
		font-size: 12px;
		color: rgba(255, 255, 255, 0.35);
		text-transform: uppercase;
		letter-spacing: 0.08em;
	}

	h2 {
		font-size: 21px;
		font-weight: 700;
		color: #fff;
		margin: 0 0 16px;
		letter-spacing: -0.02em;
	}

	/* The app's paragraphs are dark. */
	.auth-card :global(p) {
		color: inherit;
	}
	.auth-card :global(.muted) {
		color: rgba(255, 255, 255, 0.5);
		font-size: 13px;
	}
	.auth-card :global(.panel) {
		padding: 12px 14px;
		border-radius: 10px;
		background: rgba(255, 255, 255, 0.05);
		border: 1px solid rgba(255, 255, 255, 0.1);
		margin: 0 0 16px;
	}
	.auth-card :global(.actions) {
		display: flex;
		flex-direction: column;
		gap: 10px;
		margin-top: 20px;
	}
	.auth-card :global(a.link) {
		color: #8fb8e6;
		text-decoration: none;
	}
	.auth-card :global(a.link:hover) {
		text-decoration: underline;
	}
</style>
