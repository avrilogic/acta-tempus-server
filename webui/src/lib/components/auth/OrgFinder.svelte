<!-- The way to the sign-in of an organisation, by its address (specs/020). -->
<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { i18n } from '#lib/i18n/index.js';
	import { lastDoor } from '#lib/last-door.js';
	import { aroundSlug, slugFrom } from '#lib/org-address.js';

	let { orgHosts }: { orgHosts: boolean } = $props();

	const around = $derived(aroundSlug(orgHosts, page.url));
	let typed = $state(lastDoor() ?? '');

	function open(event: SubmitEvent) {
		event.preventDefault();
		const slug = slugFrom(typed);
		if (slug) goto(resolve('/(app)/enter/[slug]', { slug }));
	}
</script>

<form class="auth-sheet" onsubmit={open} data-testid="org-finder">
	<h2>{i18n.t('auth.finder.title')}</h2>
	<p class="note">{i18n.t('auth.finder.hint')}</p>
	<div class="field">
		<label for="org-slug">{i18n.t('auth.finder.address')}</label>
		<div class="line">
			<div class="address">
				{#if around.before}<span class="before">{around.before}</span>{/if}
				<Input id="org-slug" bind:value={typed} spellcheck="false" autocapitalize="none" />
				{#if around.after}<span class="after">{around.after}</span>{/if}
			</div>
			<Button type="submit" class="go">{i18n.t('auth.finder.go')}</Button>
		</div>
	</div>
</form>

<style>
	.auth-sheet {
		gap: 14px;
		padding: 24px;
	}
	.auth-sheet h2 {
		font-size: 20px;
	}
	.field {
		display: flex;
		flex-direction: column;
		gap: 6px;
	}
	.line {
		display: flex;
		flex-wrap: wrap;
		gap: 10px;
	}
	.address {
		flex: 1 1 300px;
		min-width: 0;
		display: flex;
		align-items: center;
		border: 1px solid var(--field-line);
		border-radius: 8px;
		color: var(--slate);
		font-size: 15px;
		white-space: nowrap;
	}
	.address:focus-within {
		border-color: var(--wine);
		box-shadow: 0 0 0 3px rgba(43, 108, 176, 0.1);
	}
	.address :global(input) {
		flex: 1 1 90px;
		border: 0;
		box-shadow: none;
		font-weight: 600;
	}
	.before {
		padding-left: 14px;
	}
	.before + :global(input) {
		padding-left: 2px;
	}
	.after {
		padding-right: 12px;
	}
	.address:has(.after) :global(input) {
		padding-right: 2px;
		min-width: 60px;
	}
	.line :global(.go) {
		height: 48px;
		padding: 0 22px;
		border-radius: 8px;
		background: #e8f1fa;
		color: var(--deep);
		font-weight: 700;
	}
</style>
