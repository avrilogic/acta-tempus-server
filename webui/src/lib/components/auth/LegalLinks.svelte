<!-- Imprint and privacy statement of whoever runs this installation (specs/024 FR-011). -->
<script lang="ts">
	import { signUpStatus } from '#lib/calls/sign-up.js';
	import { i18n } from '#lib/i18n/index.js';

	const status = await signUpStatus();
	const links = [
		{ url: status.imprintUrl, label: 'legal.imprint' },
		{ url: status.privacyUrl, label: 'legal.privacy' }
	].filter((link) => link.url);
</script>

{#if links.length > 0}
	<p class="legal" data-testid="legal-links">
		{#each links as link (link.label)}
			<a href={link.url} target="_blank" rel="noopener external">{i18n.t(link.label)}</a>
		{/each}
	</p>
{/if}

<style>
	.legal {
		display: flex;
		justify-content: center;
		flex-wrap: wrap;
		gap: 4px 18px;
		margin: 0;
		font-size: 13px;
		line-height: 1.5;
	}
	.legal a {
		color: inherit;
		font-weight: 400;
	}
</style>
