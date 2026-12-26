<!-- Sub-navigation of a settings area as tabs (docu/feat/collaboration S1).
	Links, not in-page tabs: every tab is its own route. Scrolls sideways on
	narrow screens. -->
<script lang="ts">
	import { page } from '$app/state';

	type Tab = { href: string; label: string; exact?: boolean; testId?: string };

	let { tabs, label }: { tabs: Tab[]; label: string } = $props();

	function isActive(tab: Tab) {
		const path = page.url.pathname;
		return tab.exact ? path === tab.href : path === tab.href || path.startsWith(tab.href + '/');
	}
</script>

<nav class="section-tabs" aria-label={label}>
	{#each tabs as tab (tab.href)}
		<!-- hrefs come resolve()d from the layouts -->
		<!-- eslint-disable svelte/no-navigation-without-resolve -->
		<a
			href={tab.href}
			class={['section-tabs__tab', { active: isActive(tab) }]}
			aria-current={isActive(tab) ? 'page' : undefined}
			data-testid={tab.testId}
		>
			{tab.label}
		</a>
		<!-- eslint-enable svelte/no-navigation-without-resolve -->
	{/each}
</nav>

<style>
	.section-tabs {
		display: flex;
		gap: 2px;
		border-bottom: 1px solid var(--line);
		margin-bottom: var(--s-5);
		overflow-x: auto;
		scrollbar-width: none;
	}
	.section-tabs::-webkit-scrollbar {
		display: none;
	}
	.section-tabs__tab {
		flex-shrink: 0;
		padding: 10px 14px;
		font-size: 13px;
		font-weight: 600;
		color: var(--slate);
		text-decoration: none;
		border-bottom: 2px solid transparent;
		margin-bottom: -1px;
		transition:
			color 120ms,
			border-color 120ms;
	}
	.section-tabs__tab:hover {
		color: var(--ink);
	}
	.section-tabs__tab.active {
		color: var(--wine);
		border-bottom-color: var(--wine);
	}
</style>
