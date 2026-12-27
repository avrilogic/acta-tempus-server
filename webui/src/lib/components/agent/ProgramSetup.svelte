<!-- How to connect a program that signs in by itself (specs/024): the address, and
	what to do with it. -->
<script lang="ts">
	import { Button } from '#lib/components/ui/button/index.js';
	import { i18n } from '#lib/i18n/index.js';
	import { copyText } from './copy.js';

	const url = `${location.origin}/mcp`;
	const cli = `claude mcp add --transport http actatempus ${url}`;

	let address = $state<HTMLElement>();
	let command = $state<HTMLElement>();
</script>

<div class="setup" data-testid="program-setup">
	<div class="line">
		<code bind:this={address} data-testid="program-address">{url}</code>
		<Button size="sm" onclick={() => copyText(url, address)} data-testid="program-copy">
			{i18n.t('apiKeys.created.copy')}
		</Button>
	</div>
	<h4>{i18n.t('programs.claude')}</h4>
	<ol>
		<li>
			{i18n.t('programs.claude1')}
			<a href="https://claude.ai/customize/connectors" target="_blank" rel="noopener external">
				claude.ai/customize/connectors
			</a>
		</li>
		<li>{i18n.t('programs.claude2')}</li>
		<li>{i18n.t('programs.claude3')}</li>
	</ol>
	<h4>ChatGPT</h4>
	<p>{i18n.t('programs.chatgpt')}</p>
	<h4>{i18n.t('programs.claudeCode')}</h4>
	<div class="line">
		<code bind:this={command}>{cli}</code>
		<Button size="sm" variant="outline" onclick={() => copyText(cli, command)}>
			{i18n.t('apiKeys.created.copy')}
		</Button>
	</div>
	<p>{i18n.t('programs.claudeCodeThen')}</p>
	<h4>{i18n.t('programs.other')}</h4>
	<p>{i18n.t('programs.otherHint')}</p>
</div>

<style>
	.setup {
		display: flex;
		flex-direction: column;
		gap: 8px;
		font-size: 14px;
		color: var(--slate);
	}
	.line {
		display: flex;
		align-items: center;
		gap: 10px;
	}
	code {
		flex: 1;
		min-width: 0;
		padding: 8px 10px;
		border: 1px solid var(--line);
		border-radius: 6px;
		background: var(--paper-2);
		color: var(--ink);
		font-size: 13px;
		overflow-wrap: anywhere;
	}
	h4 {
		margin: 10px 0 0;
		color: var(--ink);
		font-size: 14px;
		font-weight: 600;
	}
	ol {
		margin: 0;
		padding-left: 20px;
		list-style: decimal;
		line-height: 1.6;
	}
	p {
		margin: 0;
		color: inherit;
		font-size: inherit;
	}
	a {
		color: var(--link);
	}
</style>
