<!-- Preview of a document with its actions: images, PDFs, Markdown (rendered,
	sanitised) and text; rename, edit text, download, delete
	(docu/feat/collaboration D3). -->
<script lang="ts">
	import { marked } from 'marked';
	import DOMPurify from 'dompurify';
	import { toast } from 'svelte-sonner';
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import {
		ArrowLeft01Icon,
		ArrowRight01Icon,
		Delete02Icon,
		Download04Icon,
		PencilEdit02Icon
	} from '@hugeicons/core-free-icons';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { confirmDialog } from '#lib/confirm.svelte.js';
	import { fileKind, formatBytes } from '#lib/files.js';
	import { errorMessage } from '#lib/api.js';
	import { deleteDocument, MAX_NOTE_BYTES, renameDocument, saveNote } from '#lib/calls/files.js';
	import { i18n } from '#lib/i18n/index.js';
	import type { Document } from '#lib/types.js';
	import type { Snippet } from 'svelte';

	let {
		doc = $bindable(null),
		list = [],
		onChanged,
		context
	}: {
		/** The open document; null closes the dialog. */
		doc: Document | null;
		/** Siblings for previous/next. */
		list?: Document[];
		/** After rename, edit or delete. */
		onChanged?: () => void;
		/** Extra line under the title, e.g. the entry or project. */
		context?: Snippet<[Document]>;
	} = $props();

	let text = $state('');
	let loadingText = $state(false);
	let editing = $state(false);
	let renaming = $state(false);
	let newName = $state('');
	let busy = $state(false);

	const kind = $derived(doc ? fileKind(doc.mimeType) : 'other');
	const index = $derived(doc ? list.findIndex((d) => d.id === doc!.id) : -1);

	$effect(() => {
		const current = doc;
		editing = false;
		renaming = false;
		text = '';
		if (
			!current ||
			(fileKind(current.mimeType) !== 'markdown' && fileKind(current.mimeType) !== 'text')
		)
			return;
		loadingText = true;
		fetch(`/api/documents/${current.id}`)
			.then((res) => res.text())
			.then((body) => {
				if (doc?.id === current.id) text = body;
			})
			.finally(() => (loadingText = false));
	});

	function renderMd(src: string): string {
		// Documents written by one person are read by others: sanitise (stored XSS).
		return DOMPurify.sanitize(marked.parse(src, { async: false }) as string);
	}

	function step(delta: number) {
		const next = list[index + delta];
		if (next) doc = next;
	}

	async function saveText() {
		if (!doc) return;
		if (new Blob([text]).size > MAX_NOTE_BYTES) {
			toast.error(i18n.t('files.tooLarge', { size: formatBytes(MAX_NOTE_BYTES) }));
			return;
		}
		busy = true;
		try {
			await saveNote(doc.id, text);
			editing = false;
			toast.success(i18n.t('files.saved'));
			onChanged?.();
		} catch (err) {
			toast.error(errorMessage(err, i18n.t('files.saveFailed')));
		} finally {
			busy = false;
		}
	}

	async function rename() {
		if (!doc || !newName.trim()) return;
		busy = true;
		try {
			await renameDocument(doc.id, newName);
			doc = { ...doc, filename: newName.trim() };
			renaming = false;
			onChanged?.();
		} catch (err) {
			toast.error(errorMessage(err, i18n.t('files.saveFailed')));
		} finally {
			busy = false;
		}
	}

	async function remove() {
		if (!doc) return;
		const target = doc;
		const ok = await confirmDialog({
			title: i18n.t('files.deleteTitle', { name: target.filename }),
			description: i18n.t('files.deleteBody')
		});
		if (!ok) return;
		try {
			await deleteDocument(target.id);
			toast.success(i18n.t('files.deleted'));
			doc = null;
			onChanged?.();
		} catch (err) {
			toast.error(errorMessage(err, i18n.t('files.deleteFailed')));
		}
	}
</script>

<svelte:window
	onkeydown={(e) => {
		if (!doc || editing || renaming) return;
		if (e.key === 'ArrowLeft') step(-1);
		if (e.key === 'ArrowRight') step(1);
	}}
/>

<Dialog.Root
	open={doc !== null}
	onOpenChange={(open) => {
		if (!open) doc = null;
	}}
>
	<Dialog.Content class="preview !flex !max-h-[92vh] !flex-col gap-0 p-0 sm:max-w-4xl">
		{#if doc}
			<Dialog.Header class="shrink-0 gap-1 border-b border-[var(--line)] px-5 pt-4 pr-14 pb-3">
				{#if renaming}
					<form
						class="flex gap-2"
						onsubmit={(e) => {
							e.preventDefault();
							rename();
						}}
					>
						<Input bind:value={newName} aria-label={i18n.t('files.rename')} />
						<Button type="submit" size="sm" disabled={busy}>{i18n.t('common.save')}</Button>
						<Button type="button" size="sm" variant="ghost" onclick={() => (renaming = false)}>
							{i18n.t('common.cancel')}
						</Button>
					</form>
				{:else}
					<Dialog.Title class="truncate text-base">{doc.filename}</Dialog.Title>
				{/if}
				<Dialog.Description class="text-xs">
					{formatBytes(doc.size)} · {i18n.formatDate(new Date(doc.createdAt))}
					{#if context}· {@render context(doc)}{/if}
				</Dialog.Description>
			</Dialog.Header>

			<div class="preview__body">
				{#if kind === 'image'}
					<img src="/api/documents/{doc.id}" alt={doc.filename} class="preview__img" />
				{:else if kind === 'pdf'}
					<iframe src="/api/documents/{doc.id}" title={doc.filename} class="preview__pdf"></iframe>
				{:else if kind === 'markdown' || kind === 'text'}
					{#if loadingText}
						<p class="preview__hint">{i18n.t('common.loading')}</p>
					{:else if editing}
						<Textarea bind:value={text} rows={18} class="font-mono text-[13px]" />
					{:else if kind === 'markdown'}
						<!-- eslint-disable-next-line svelte/no-at-html-tags -- sanitised by DOMPurify -->
						<div class="prose prose-sm max-w-none">{@html renderMd(text)}</div>
					{:else}
						<pre class="preview__text">{text}</pre>
					{/if}
				{:else}
					<div class="preview__none">
						<p>{i18n.t('files.noPreview')}</p>
						<Button href="/api/documents/{doc.id}?download" download={doc.filename}>
							<HugeiconsIcon icon={Download04Icon} size={15} />
							{i18n.t('common.download')}
						</Button>
					</div>
				{/if}
			</div>

			<div class="preview__footer">
				<div class="flex gap-1">
					<Button
						variant="ghost"
						size="icon"
						disabled={index <= 0}
						onclick={() => step(-1)}
						aria-label={i18n.t('files.previous')}
					>
						<HugeiconsIcon icon={ArrowLeft01Icon} size={16} />
					</Button>
					<Button
						variant="ghost"
						size="icon"
						disabled={index < 0 || index >= list.length - 1}
						onclick={() => step(1)}
						aria-label={i18n.t('files.next')}
					>
						<HugeiconsIcon icon={ArrowRight01Icon} size={16} />
					</Button>
				</div>
				<div class="flex flex-wrap justify-end gap-2">
					{#if editing}
						<Button variant="outline" onclick={() => (editing = false)}>
							{i18n.t('common.cancel')}
						</Button>
						<Button onclick={saveText} disabled={busy}>{i18n.t('common.save')}</Button>
					{:else}
						{#if kind === 'markdown' || kind === 'text'}
							<Button variant="outline" onclick={() => (editing = true)}>
								<HugeiconsIcon icon={PencilEdit02Icon} size={15} />
								{i18n.t('common.edit')}
							</Button>
						{/if}
						<Button
							variant="outline"
							onclick={() => {
								newName = doc?.filename ?? '';
								renaming = true;
							}}
						>
							{i18n.t('files.rename')}
						</Button>
						<Button
							variant="outline"
							href="/api/documents/{doc.id}?download"
							download={doc.filename}
						>
							<HugeiconsIcon icon={Download04Icon} size={15} />
							{i18n.t('common.download')}
						</Button>
						<Button variant="outline" class="text-[var(--danger)]" onclick={remove}>
							<HugeiconsIcon icon={Delete02Icon} size={15} />
							{i18n.t('common.delete')}
						</Button>
					{/if}
				</div>
			</div>
		{/if}
	</Dialog.Content>
</Dialog.Root>

<style>
	.preview__body {
		flex: 1;
		min-height: 240px;
		overflow: auto;
		padding: 16px 20px;
		background: var(--paper);
	}
	.preview__img {
		display: block;
		max-width: 100%;
		max-height: 70vh;
		margin: 0 auto;
		object-fit: contain;
	}
	.preview__pdf {
		width: 100%;
		height: 70vh;
		border: none;
		background: #fff;
	}
	.preview__text {
		white-space: pre-wrap;
		font-family: var(--font-mono);
		font-size: 13px;
		margin: 0;
	}
	.preview__hint {
		color: var(--slate);
		font-size: 13px;
	}
	.preview__none {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 12px;
		padding: 48px 0;
		color: var(--slate);
		font-size: 13px;
	}
	.preview__footer {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 8px;
		padding: 10px 16px;
		border-top: 1px solid var(--line);
		flex-wrap: wrap;
	}
</style>
