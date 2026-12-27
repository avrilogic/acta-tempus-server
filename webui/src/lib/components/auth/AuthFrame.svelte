<!-- The pages before the sign-in: what this is about on blue, the form on white.
	On a phone `aside` follows the form. -->
<script lang="ts">
	import '#lib/assets/display-font.css';
	import type { Snippet } from 'svelte';
	import { i18n } from '#lib/i18n/index.js';
	import LegalLinks from './LegalLinks.svelte';

	let {
		headline,
		lead = '',
		mark,
		phone,
		aside,
		asideOnPhone = true,
		corner,
		children
	}: {
		headline: string;
		lead?: string;
		/** Above the headline. */
		mark?: Snippet;
		/** Takes the place of `lead` on a phone. */
		phone?: Snippet;
		aside?: Snippet;
		asideOnPhone?: boolean;
		/** The way to the other page, above the form. */
		corner?: Snippet;
		children: Snippet;
	} = $props();
</script>

<div class="auth">
	<div class="brand">
		<img src="/favicon.svg" alt="" width="34" height="34" />
		<span>{i18n.t('app.name')}</span>
	</div>
	<header>
		{@render mark?.()}
		<h1>{headline}</h1>
		{#if lead}<p class={{ wide: phone }}>{lead}</p>{/if}
		{#if phone}<div class="phone">{@render phone()}</div>{/if}
	</header>
	<main>
		{#if corner}<p class="corner">{@render corner()}</p>{/if}
		<div class="form">{@render children()}</div>
		<svelte:boundary>
			<LegalLinks />
			{#snippet pending()}{/snippet}
			{#snippet failed()}{/snippet}
		</svelte:boundary>
	</main>
	{#if aside}<div class={['aside', { wide: !asideOnPhone }]}>{@render aside()}</div>{/if}
</div>

<style>
	.auth {
		--display: 'Schibsted Grotesk', 'Open Sans', system-ui, sans-serif;
		--deep: #163f6e;
		--field-line: #a9b9ca;
		--ink: #16202c;
		--slate: #46566a;
		--line: #d5dfea;
		--paper: #f3f7fb;
		min-height: 100dvh;
		display: grid;
		grid-template:
			'brand main' auto
			'head main' 1fr
			'aside main' 1fr / minmax(0, 1fr) minmax(0, 1.08fr);
		column-gap: 0;
		background: var(--deep);
		color: var(--ink);
		font-size: 16px;
		line-height: 1.5;
	}
	.brand {
		grid-area: brand;
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 32px 48px 0;
		color: #fff;
		font: 700 19px/1.3 var(--display);
	}
	header {
		grid-area: head;
		align-self: end;
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 14px;
		padding: 40px 48px 20px;
		color: #fff;
	}
	h1 {
		margin: 0;
		color: inherit;
		font: 800 clamp(30px, 3.6vw, 46px) / 1.06 var(--display);
		letter-spacing: -0.022em;
		text-wrap: balance;
		overflow-wrap: anywhere;
	}
	header p {
		margin: 0;
		max-width: 32em;
		color: #d6e4f3;
		font-size: 17px;
	}
	.phone {
		display: none;
	}
	.aside {
		grid-area: aside;
		min-width: 0;
		padding: 20px 48px 48px;
	}
	main {
		grid-area: main;
		display: flex;
		flex-direction: column;
		align-items: center;
		padding: 32px 48px 40px;
		background: #fff;
	}
	.corner {
		align-self: flex-end;
		margin: 0;
		color: var(--slate);
		font-size: 15px;
	}
	.form {
		width: 100%;
		max-width: 480px;
		margin: auto;
		padding-top: 24px;
	}

	/* What the pages put in. */
	.auth :global(a) {
		color: #1a4f8a;
		font-weight: 600;
	}
	.auth :global(form) {
		display: flex;
		flex-direction: column;
		gap: 18px;
	}
	.auth :global(h2) {
		margin: 0;
		color: var(--ink);
		font: 700 28px/1.2 var(--display);
		letter-spacing: -0.015em;
		overflow-wrap: anywhere;
	}
	.auth :global(.note) {
		margin: 0;
		color: var(--slate);
		font-size: 15px;
	}
	.auth :global(.failure) {
		margin: 0;
		color: var(--danger);
		font-size: 15px;
		font-weight: 500;
	}
	.auth :global(.panel) {
		padding: 14px 16px;
		border: 1px solid var(--line);
		border-radius: 8px;
		background: var(--paper);
		font-size: 15px;
	}
	.auth :global(.panel p) {
		margin: 4px 0 0;
		color: var(--slate);
	}
	.auth :global(.pair) {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		align-items: start;
		gap: 14px;
	}
	main :global(.legal) {
		padding-top: 28px;
		color: var(--slate);
	}
	.auth :global([data-slot='form-item']) {
		display: flex;
		flex-direction: column;
		gap: 6px;
		min-width: 0;
	}
	.auth :global(label) {
		color: var(--ink);
		font-size: 15px;
		font-weight: 600;
		letter-spacing: normal;
		text-transform: none;
	}
	.auth :global([data-slot='input']) {
		height: 48px;
		padding: 0 14px;
		border-color: var(--field-line);
		border-radius: 8px;
		font-size: 16px;
	}
	.auth :global(.submit) {
		width: 100%;
		height: 52px;
		border-radius: 8px;
		font: 700 17px/1 var(--display);
	}
	.auth :global(.provider) {
		width: 100%;
		height: 52px;
		border-radius: 8px;
		font-size: 16px;
		font-weight: 600;
	}
	.auth :global(.or) {
		display: flex;
		align-items: center;
		gap: 12px;
		margin: 0;
		color: var(--slate);
		font-size: 14px;
	}
	.auth :global(.or::before),
	.auth :global(.or::after) {
		content: '';
		flex: 1;
		height: 1px;
		background: var(--line);
	}
	.auth :global(.textlink) {
		padding: 0;
		border: 0;
		background: none;
		color: #1a4f8a;
		font: inherit;
		font-weight: 600;
		text-decoration: underline;
		cursor: pointer;
	}
	.auth :global(.auth-sheet) {
		padding: 18px 20px 20px;
		border-radius: 12px;
		background: #fff;
		box-shadow: 0 24px 60px rgba(8, 25, 48, 0.35);
	}

	.auth :global([data-fs-field-errors]:empty) {
		display: none;
	}

	@media (max-width: 960px) {
		.wide {
			display: none;
		}
		.phone {
			display: block;
		}
		.auth {
			grid-template:
				'brand' auto
				'head' auto
				'main' 1fr
				'aside' auto / minmax(0, 1fr);
		}
		.brand {
			padding: 20px 20px 0;
		}
		header {
			padding: 16px 20px 24px;
			gap: 10px;
		}
		header p {
			font-size: 16px;
		}
		main {
			padding: 22px 20px 32px;
		}
		.form {
			margin: 0 auto;
			padding-top: 12px;
		}
		.aside {
			padding: 24px 20px 32px;
		}
	}
</style>
