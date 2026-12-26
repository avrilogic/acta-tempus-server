<script lang="ts">
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { Robot01Icon } from '@hugeicons/core-free-icons';
	import { i18n } from '#lib/i18n/index.js';

	/**
	 * "Agent" on an entry whose last change came over MCP (specs/013 R10);
	 * the tooltip names the client, the history names the key.
	 */
	let { via, compact = false }: { via: string | null | undefined; compact?: boolean } = $props();

	const client = $derived(via?.replace(/^mcp\//, '') ?? '');
</script>

{#if via}
	<span
		class={['agent-marker', { 'agent-marker--compact': compact }]}
		title={i18n.t('agent.markerTitle', { client })}
		aria-label={i18n.t('agent.markerTitle', { client })}
		data-testid="agent-marker"
	>
		<HugeiconsIcon icon={Robot01Icon} size={compact ? 11 : 12} strokeWidth={2} />
		{#if !compact}<span>{i18n.t('agent.marker')}</span>{/if}
	</span>
{/if}

<style>
	.agent-marker {
		display: inline-flex;
		align-items: center;
		gap: 3px;
		padding: 0 6px;
		height: 18px;
		border-radius: 9px;
		font-size: 11px;
		font-weight: 600;
		line-height: 1;
		color: var(--wine, #6b2c3e);
		background: color-mix(in srgb, var(--wine, #6b2c3e) 10%, transparent);
		white-space: nowrap;
		flex-shrink: 0;
		vertical-align: middle;
	}
	.agent-marker--compact {
		padding: 0 3px;
		height: 14px;
	}
</style>
