<script lang="ts">
	import { Button } from '#lib/components/ui/button/index.js';
	import { i18n } from '#lib/i18n/index.js';
	import { copyText } from './copy.js';

	/**
	 * How to connect Claude Code (specs/013 R18): `.mcp.json` with the key in
	 * an environment variable, or the one-line `claude mcp add`. The command has
	 * the key in it while a new key is shown, otherwise a placeholder.
	 */
	let { key }: { key?: string } = $props();

	const url = `${location.origin}/mcp`;
	const mcpJson = JSON.stringify(
		{
			mcpServers: {
				'acta-tempus': {
					type: 'http',
					url,
					headers: { Authorization: 'Bearer ${ACTA_TEMPUS_KEY}' }
				}
			}
		},
		null,
		2
	);
	const cli = $derived(
		`claude mcp add --transport http acta-tempus ${url} --header "Authorization: Bearer ${key ?? `<${i18n.t('apiKeys.setup.placeholder')}>`}"`
	);

	let mcpJsonLines = $state<HTMLElement>();
	let cliLines = $state<HTMLElement>();
</script>

<div class="setup" data-testid="api-key-setup">
	<div class="setup__hd">
		<p class="setup__text">{i18n.t('apiKeys.setup.mcpJson')}</p>
		<Button
			size="sm"
			variant="outline"
			data-testid="api-key-copy-json"
			onclick={() => copyText(mcpJson, mcpJsonLines)}
		>
			{i18n.t('apiKeys.created.copy')}
		</Button>
	</div>
	<pre class="setup__code" bind:this={mcpJsonLines}>{mcpJson}</pre>
	<div class="setup__hd">
		<p class="setup__text">
			{i18n.t(key ? 'apiKeys.setup.cliReady' : 'apiKeys.setup.cli')}
		</p>
		<Button
			size="sm"
			variant="outline"
			data-testid="api-key-copy-command"
			onclick={() => copyText(cli, cliLines)}
		>
			{i18n.t('apiKeys.created.copy')}
		</Button>
	</div>
	<pre class="setup__code" bind:this={cliLines}>{cli}</pre>
</div>

<style>
	.setup {
		display: flex;
		flex-direction: column;
		gap: 6px;
	}
	.setup__hd {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
	}
	.setup__text {
		margin: 0;
		font-size: 13px;
		color: var(--slate);
	}
	.setup__code {
		margin: 0 0 6px;
		padding: 8px 10px;
		border-radius: 6px;
		background: var(--paper-2);
		border: 1px solid var(--line);
		font-size: 12px;
		white-space: pre-wrap;
		word-break: break-all;
	}
</style>
