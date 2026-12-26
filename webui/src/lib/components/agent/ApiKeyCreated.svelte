<script lang="ts">
	import AppDialog from '#lib/components/AppDialog.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { i18n } from '#lib/i18n/index.js';
	import ApiKeySetup from './ApiKeySetup.svelte';
	import { copyText } from './copy.js';

	/**
	 * The new key, shown this once (specs/013 FR-002), with a copy button and
	 * the setup lines for this address, the command with the key in it.
	 */
	let { created, onClose }: { created: { key: string; name: string }; onClose: () => void } =
		$props();

	let field = $state<HTMLInputElement | null>(null);
</script>

<AppDialog
	open={true}
	onOpenChange={(v) => {
		if (!v) onClose();
	}}
	title={i18n.t('apiKeys.created.title', { name: created.name })}
	maxWidth="sm:max-w-2xl"
	bodyClass="flex flex-col gap-4"
	footerClass="gap-3"
>
	<div class="created" data-testid="api-key-created">
		<p class="created__warn">{i18n.t('apiKeys.created.once')}</p>
		<div class="created__row">
			<Input
				bind:ref={field}
				value={created.key}
				readonly
				class="font-mono text-xs"
				aria-label={i18n.t('apiKeys.created.title', { name: created.name })}
				data-testid="api-key-value"
				onfocus={(e) => (e.currentTarget as HTMLInputElement).select()}
			/>
			<Button onclick={() => copyText(created.key, field)} data-testid="api-key-copy">
				{i18n.t('apiKeys.created.copy')}
			</Button>
		</div>
		<ApiKeySetup key={created.key} />
	</div>
	{#snippet footer()}
		<Button onclick={onClose} data-testid="api-key-done">{i18n.t('apiKeys.created.done')}</Button>
	{/snippet}
</AppDialog>

<style>
	.created {
		display: flex;
		flex-direction: column;
		gap: 12px;
	}
	.created__warn {
		margin: 0;
		padding: 8px 10px;
		border-radius: 6px;
		background: color-mix(in srgb, var(--warning) 14%, transparent);
		color: var(--ink);
		font-size: 13px;
		font-weight: 600;
	}
	.created__row {
		display: flex;
		gap: 8px;
	}
</style>
