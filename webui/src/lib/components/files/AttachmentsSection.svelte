<!-- Attachments of an entry or a project: list, drop zone, notes, preview
	(docu/feat/collaboration D1–D3). Without a target (a new entry) the chosen
	files are only staged; the owner uploads them after saving. -->
<script lang="ts">
	import { page } from '$app/state';
	import { refreshAll } from '#lib/refresh.svelte.js';
	import { toast } from 'svelte-sonner';
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { Note01Icon } from '@hugeicons/core-free-icons';
	import AppDialog from '#lib/components/AppDialog.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import FileDropzone from './FileDropzone.svelte';
	import AttachmentList from './AttachmentList.svelte';
	import DocumentPreview from './DocumentPreview.svelte';
	import { createNote, uploadFile, type DocumentTarget, type PendingFile } from '#lib/uploads.js';
	import { formatBytes } from '#lib/files.js';
	import { listDocuments } from '#lib/calls/files.js';
	import { i18n } from '#lib/i18n/index.js';
	import type { Document, UploadPolicy } from '#lib/types.js';

	let {
		target,
		pending = $bindable([]),
		allowNotes = true,
		compact = false,
		emptyText
	}: {
		target: DocumentTarget | null;
		pending?: PendingFile[];
		allowNotes?: boolean;
		compact?: boolean;
		emptyText?: string;
	} = $props();

	const policy = $derived((page.data as { uploads?: UploadPolicy | null }).uploads ?? null);
	const disabledReason = $derived(
		policy && !policy.enabled
			? policy.reason === 'organization'
				? i18n.t('files.disabledOrg')
				: i18n.t('files.disabledPlatform')
			: null
	);

	let documents = $state<Document[]>([]);
	let previewDoc = $state<Document | null>(null);
	let loading = $state(false);

	async function load() {
		if (!target) return;
		loading = true;
		try {
			documents = await listDocuments(target);
		} finally {
			loading = false;
		}
	}

	$effect(() => {
		void (target && JSON.stringify(target));
		load();
	});

	let seq = 0;
	function stage(files: File[]) {
		const max = policy?.maxFileBytes ?? Infinity;
		const next: PendingFile[] = files.map((file) => ({
			key: `${Date.now()}-${seq++}`,
			file,
			progress: null,
			error: file.size > max ? i18n.t('files.tooLarge', { size: formatBytes(max) }) : undefined
		}));
		pending = [...pending, ...next];
		if (target) void uploadPending(target);
	}

	/** Uploads every staged file to `to`; failed ones stay with their message. */
	export async function uploadPending(to: DocumentTarget): Promise<number> {
		let uploaded = 0;
		for (const p of pending.filter((p) => !p.error && p.progress === null)) {
			setPending(p.key, { progress: 0 });
			try {
				const doc = await uploadFile(p.file, to, (f) => setPending(p.key, { progress: f }));
				pending = pending.filter((x) => x.key !== p.key);
				documents = [doc, ...documents];
				uploaded++;
			} catch (err) {
				setPending(p.key, { progress: null, error: (err as Error).message });
			}
		}
		if (uploaded > 0) await refreshAll();
		return uploaded;
	}

	function setPending(key: string, patch: Partial<PendingFile>) {
		pending = pending.map((p) => (p.key === key ? { ...p, ...patch } : p));
	}

	// ── Notes ──────────────────────────────────────────────────────────────
	let noteOpen = $state(false);
	let noteName = $state('');
	let noteText = $state('');
	let noteBusy = $state(false);

	async function saveNote() {
		if (!target) return;
		noteBusy = true;
		const name = noteName.trim() || i18n.t('documents.panel.defaultNoteName');
		try {
			const doc = await createNote(target, name.endsWith('.md') ? name : `${name}.md`, noteText);
			documents = [doc, ...documents];
			noteOpen = false;
			await refreshAll();
		} catch (err) {
			toast.error((err as Error).message);
		} finally {
			noteBusy = false;
		}
	}
</script>

<div class="att-section">
	<AttachmentList
		{documents}
		{pending}
		onOpen={(doc) => (previewDoc = doc)}
		onRemovePending={(key) => (pending = pending.filter((p) => p.key !== key))}
		empty={loading ? i18n.t('common.loading') : emptyText}
	/>
	<FileDropzone
		onFiles={stage}
		{disabledReason}
		maxBytes={policy?.maxFileBytes ?? null}
		{compact}
	/>
	{#if allowNotes && target && !disabledReason}
		<div>
			<Button
				type="button"
				variant="ghost"
				size="sm"
				onclick={() => {
					noteName = '';
					noteText = '';
					noteOpen = true;
				}}
			>
				<HugeiconsIcon icon={Note01Icon} size={14} />
				{i18n.t('documents.panel.markdownNote')}
			</Button>
		</div>
	{/if}
</div>

<DocumentPreview bind:doc={previewDoc} list={documents} onChanged={load} />

<AppDialog
	bind:open={noteOpen}
	title={i18n.t('documents.panel.markdownNote')}
	maxWidth="sm:max-w-xl"
>
	<div class="field">
		<Label for="note-name">{i18n.t('files.noteName')}</Label>
		<Input
			id="note-name"
			bind:value={noteName}
			placeholder={i18n.t('documents.panel.defaultNoteName')}
		/>
	</div>
	<div class="field">
		<Label for="note-text">{i18n.t('files.noteText')}</Label>
		<Textarea id="note-text" bind:value={noteText} rows={10} class="font-mono text-[13px]" />
	</div>
	{#snippet footer()}
		<Button variant="outline" onclick={() => (noteOpen = false)}>{i18n.t('common.cancel')}</Button>
		<Button onclick={saveNote} disabled={noteBusy}>{i18n.t('common.save')}</Button>
	{/snippet}
</AppDialog>

<style>
	.att-section {
		display: flex;
		flex-direction: column;
		gap: 8px;
	}
</style>
