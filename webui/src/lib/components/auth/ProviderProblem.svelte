<!-- Why a way to a provider did not lead in: the server puts a word into the
	address (specs/020). -->
<script lang="ts">
	import { page } from '$app/state';
	import { i18n } from '#lib/i18n/index.js';

	const KNOWN = [
		'cancelled',
		'unavailable',
		'expired',
		'off',
		'locked',
		'not-member',
		'full',
		'other-account'
	] as const;

	const word = $derived(page.url.searchParams.get('problem'));
	const known = $derived(KNOWN.find((k) => k === word) ?? 'invalid');
</script>

{#if word}
	<div class="alert alert--danger" role="alert" data-testid="provider-problem">
		{i18n.t(`auth.problem.${known}`)}
	</div>
{/if}
