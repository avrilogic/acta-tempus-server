<!-- Documents of one entry or project, plus uploads in progress. -->
<script lang="ts">
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { Cancel01Icon, Download04Icon } from '@hugeicons/core-free-icons';
	import FileIcon from './FileIcon.svelte';
	import { formatBytes } from '#lib/files.js';
	import { i18n } from '#lib/i18n/index.js';
	import type { Document } from '#lib/types.js';
	import type { PendingFile } from '#lib/uploads.js';

	let {
		documents,
		pending = [],
		onOpen,
		onRemovePending,
		empty
	}: {
		documents: Document[];
		pending?: PendingFile[];
		onOpen?: (doc: Document) => void;
		onRemovePending?: (key: string) => void;
		empty?: string;
	} = $props();
</script>

{#if documents.length === 0 && pending.length === 0}
	{#if empty}<p class="att-empty">{empty}</p>{/if}
{:else}
	<ul class="att-list" data-testid="attachments">
		{#each pending as p (p.key)}
			<li class={['att', { 'att--error': p.error }]} data-testid="pending-file">
				<FileIcon mimeType={p.file.type || 'application/octet-stream'} />
				<div class="att__main">
					<div class="att__name">{p.file.name}</div>
					<div class="att__meta">
						{#if p.error}
							<span class="att__error">{p.error}</span>
						{:else if p.progress === null}
							{formatBytes(p.file.size)} · {i18n.t('files.uploadOnSave')}
						{:else}
							<span class="att__bar">
								<span style="width:{Math.round(p.progress * 100)}%"></span>
							</span>
						{/if}
					</div>
				</div>
				{#if onRemovePending && (p.progress === null || p.error)}
					<button
						type="button"
						class="att__icon-btn"
						title={i18n.t('common.remove')}
						onclick={() => onRemovePending(p.key)}
					>
						<HugeiconsIcon icon={Cancel01Icon} size={14} />
					</button>
				{/if}
			</li>
		{/each}
		{#each documents as doc (doc.id)}
			<li class="att" data-testid="attachment">
				<button type="button" class="att__open" onclick={() => onOpen?.(doc)}>
					<FileIcon mimeType={doc.mimeType} />
					<div class="att__main">
						<div class="att__name">{doc.filename}</div>
						<div class="att__meta">
							{formatBytes(doc.size)} · {i18n.formatDate(new Date(doc.createdAt))}
						</div>
					</div>
				</button>
				<!-- a file download, not a page -->
				<!-- eslint-disable svelte/no-navigation-without-resolve -->
				<a
					class="att__icon-btn"
					href="/api/documents/{doc.id}?download"
					download={doc.filename}
					title={i18n.t('common.download')}
				>
					<HugeiconsIcon icon={Download04Icon} size={14} />
				</a>
				<!-- eslint-enable svelte/no-navigation-without-resolve -->
			</li>
		{/each}
	</ul>
{/if}

<style>
	.att-empty {
		font-size: 12px;
		color: var(--mute);
		margin: 0;
	}
	.att-list {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 4px;
	}
	.att {
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 4px 6px;
		border-radius: var(--r-2, 6px);
	}
	.att:hover {
		background: var(--paper);
	}
	.att--error {
		background: color-mix(in srgb, var(--danger) 7%, transparent);
	}
	.att__open {
		flex: 1;
		min-width: 0;
		display: flex;
		align-items: center;
		gap: 10px;
		border: none;
		background: none;
		padding: 0;
		cursor: pointer;
		text-align: left;
		color: inherit;
	}
	.att__main {
		flex: 1;
		min-width: 0;
	}
	.att__name {
		font-size: 13px;
		font-weight: 600;
		color: var(--ink);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.att__meta {
		font-size: 11px;
		color: var(--slate);
	}
	.att__error {
		color: var(--danger);
	}
	.att__bar {
		display: block;
		height: 4px;
		margin-top: 4px;
		border-radius: 999px;
		background: var(--bg-sub);
		overflow: hidden;
	}
	.att__bar span {
		display: block;
		height: 100%;
		background: var(--wine);
		transition: width 150ms;
	}
	.att__icon-btn {
		flex-shrink: 0;
		display: inline-flex;
		align-items: center;
		justify-content: center;
		width: 28px;
		height: 28px;
		border: none;
		border-radius: 6px;
		background: none;
		color: var(--slate);
		cursor: pointer;
	}
	.att__icon-btn:hover {
		background: var(--bg-sub);
		color: var(--ink);
	}
</style>
