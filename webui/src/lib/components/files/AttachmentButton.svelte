<!-- Paperclip button of an entry row with the number of attachments (D6). -->
<script lang="ts">
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { Attachment01Icon } from '@hugeicons/core-free-icons';
	import { i18n } from '#lib/i18n/index.js';

	let {
		count = 0,
		onclick,
		size = 'sm'
	}: { count?: number; onclick: () => void; size?: 'sm' | 'xs' } = $props();
</script>

<button
	type="button"
	class={[
		'btn btn--icon btn--ghost attach-btn',
		{ 'btn--sm': size === 'sm', 'attach-btn--has': count > 0 }
	]}
	title={count > 0
		? i18n.t('files.attachmentsCount', { n: count })
		: i18n.t('dashboard.attachments')}
	aria-label={count > 0
		? i18n.t('files.attachmentsCount', { n: count })
		: i18n.t('dashboard.attachments')}
	data-testid="attachment-button"
	{onclick}
>
	<HugeiconsIcon icon={Attachment01Icon} size={14} strokeWidth={1.9} />
	{#if count > 0}<span class="attach-btn__count">{count}</span>{/if}
</button>

<style>
	.attach-btn {
		position: relative;
	}
	.attach-btn--has {
		color: var(--wine);
	}
	.attach-btn__count {
		position: absolute;
		top: -3px;
		right: -3px;
		min-width: 15px;
		height: 15px;
		padding: 0 3px;
		border-radius: 999px;
		background: var(--wine);
		color: #fff;
		font-size: 9px;
		font-weight: 700;
		line-height: 15px;
		text-align: center;
	}
</style>
