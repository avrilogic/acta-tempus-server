<script lang="ts">
	import { refreshAll } from '#lib/refresh.svelte.js';
	import { resolve } from '$app/paths';
	import { toast } from 'svelte-sonner';
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import {
		CloudUploadIcon,
		Download04Icon,
		GridViewIcon,
		ListViewIcon,
		Search01Icon
	} from '@hugeicons/core-free-icons';
	import * as Tabs from '#lib/components/ui/tabs/index.js';
	import * as Select from '#lib/components/ui/select/index.js';
	import * as ToggleGroup from '#lib/components/ui/toggle-group/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import AppDialog from '#lib/components/AppDialog.svelte';
	import FileDropzone from '#lib/components/files/FileDropzone.svelte';
	import FileIcon from '#lib/components/files/FileIcon.svelte';
	import AttachmentList from '#lib/components/files/AttachmentList.svelte';
	import DocumentPreview from '#lib/components/files/DocumentPreview.svelte';
	import ScreenshotsGallery from '#lib/components/files/ScreenshotsGallery.svelte';
	import { fileKind, formatBytes, type FileKind } from '#lib/files.js';
	import { uploadFile, type PendingFile } from '#lib/uploads.js';
	import { can } from '#lib/store/user.js';
	import { i18n } from '#lib/i18n/index.js';
	import type { DocumentRow } from '#lib/calls/files.js';
	import type { Document } from '#lib/types.js';

	let { data } = $props();

	const projects = $derived(data.projects);
	const customers = $derived(data.customers);
	const uploads = $derived(data.uploads);
	const screenshotsOn = $derived(Boolean(data.organization?.screenshotsEnabled));

	let tab = $state('docs');

	// ── Filters ──────────────────────────────────────────────────────────────
	let search = $state('');
	let kind = $state<'all' | FileKind | 'notes'>('all');
	let projectFilter = $state('all');
	let scope = $state('all');
	let sort = $state('newest');
	let view = $state<'list' | 'grid'>('list');

	const kindItems = $derived.by(() => {
		void i18n.locale;
		return [
			{ value: 'all', label: i18n.t('documents.filter.all') },
			{ value: 'image', label: i18n.t('documents.filter.images') },
			{ value: 'pdf', label: 'PDF' },
			{ value: 'notes', label: i18n.t('files.filterNotes') },
			{ value: 'other', label: i18n.t('documents.filter.other') }
		];
	});
	const projectItems = $derived([
		{ value: 'all', label: i18n.t('files.allProjects') },
		...projects.map((p) => ({ value: p.id, label: p.title }))
	]);
	const scopeItems = $derived.by(() => {
		void i18n.locale;
		return [
			{
				value: 'all',
				label: $can('entries:read:all') ? i18n.t('files.scopeAll') : i18n.t('files.scopeVisible')
			},
			{ value: 'mine', label: i18n.t('files.scopeMine') }
		];
	});
	const sortItems = $derived.by(() => {
		void i18n.locale;
		return [
			{ value: 'newest', label: i18n.t('files.sortNewest') },
			{ value: 'oldest', label: i18n.t('files.sortOldest') },
			{ value: 'name', label: i18n.t('files.sortName') },
			{ value: 'size', label: i18n.t('files.sortSize') }
		];
	});
	const labelOf = (items: { value: string; label: string }[], v: string) =>
		items.find((i) => i.value === v)?.label ?? '';

	const filtered = $derived.by(() => {
		const q = search.trim().toLowerCase();
		const rows = data.documents.filter((d) => {
			const k = fileKind(d.mimeType);
			if (kind === 'notes' && k !== 'markdown' && k !== 'text') return false;
			if (kind !== 'all' && kind !== 'notes' && k !== kind) return false;
			if (projectFilter !== 'all' && d.projectId !== projectFilter) return false;
			if (scope === 'mine' && !d.mine) return false;
			if (
				q &&
				!d.filename.toLowerCase().includes(q) &&
				!(d.projectTitle ?? '').toLowerCase().includes(q) &&
				!(d.entryDescription ?? '').toLowerCase().includes(q)
			) {
				return false;
			}
			return true;
		});
		const by: Record<string, (a: DocumentRow, b: DocumentRow) => number> = {
			newest: (a, b) => b.createdAt - a.createdAt,
			oldest: (a, b) => a.createdAt - b.createdAt,
			name: (a, b) => i18n.compare(a.filename, b.filename),
			size: (a, b) => b.size - a.size
		};
		return [...rows].sort(by[sort]);
	});

	const totalBytes = $derived(data.documents.reduce((s, d) => s + d.size, 0));

	function customerOf(row: DocumentRow) {
		return row.customerId ? customers.find((c) => c.id === row.customerId) : null;
	}

	// ── Preview ──────────────────────────────────────────────────────────────
	let previewDoc = $state<Document | null>(null);

	// ── Upload ───────────────────────────────────────────────────────────────
	let uploadOpen = $state(false);
	let targetKind = $state<'project' | 'entry'>('project');
	let targetProject = $state('');
	let targetEntry = $state('');
	let pending = $state<PendingFile[]>([]);
	let uploading = $state(false);

	const disabledReason = $derived(
		uploads && !uploads.enabled
			? uploads.reason === 'organization'
				? i18n.t('files.disabledOrg')
				: i18n.t('files.disabledPlatform')
			: null
	);
	const entryItems = $derived(
		data.uploadEntries.map((e) => ({
			value: e.id,
			label: `${i18n.formatDate(new Date(e.startedAt))} · ${projects.find((p) => p.id === e.projectId)?.title ?? '—'}${e.description ? ` · ${e.description}` : ''}`
		}))
	);
	const target = $derived(
		targetKind === 'project'
			? targetProject
				? { projectId: targetProject }
				: null
			: targetEntry
				? { entryId: targetEntry }
				: null
	);

	function openUpload() {
		pending = [];
		targetKind = 'project';
		targetProject = projectFilter !== 'all' ? projectFilter : (projects[0]?.id ?? '');
		targetEntry = data.uploadEntries[0]?.id ?? '';
		uploadOpen = true;
	}

	let seq = 0;
	function stage(files: File[]) {
		pending = [
			...pending,
			...files.map((file) => ({
				key: `${Date.now()}-${seq++}`,
				file,
				progress: null,
				error:
					uploads && file.size > uploads.maxFileBytes
						? i18n.t('files.tooLarge', { size: formatBytes(uploads.maxFileBytes) })
						: undefined
			}))
		];
	}

	async function runUpload() {
		if (!target) return;
		uploading = true;
		let done = 0;
		for (const p of pending.filter((p) => !p.error && p.progress === null)) {
			pending = pending.map((x) => (x.key === p.key ? { ...x, progress: 0 } : x));
			try {
				await uploadFile(p.file, target, (f) => {
					pending = pending.map((x) => (x.key === p.key ? { ...x, progress: f } : x));
				});
				pending = pending.filter((x) => x.key !== p.key);
				done++;
			} catch (err) {
				pending = pending.map((x) =>
					x.key === p.key ? { ...x, progress: null, error: (err as Error).message } : x
				);
			}
		}
		uploading = false;
		if (done > 0) {
			toast.success(i18n.t('files.uploaded', { n: done }));
			await refreshAll();
		}
		if (pending.length === 0) uploadOpen = false;
	}
</script>

<div class="page">
	<div class="page__header">
		<div>
			<h1 class="page__title">{i18n.t('documents.title')}</h1>
			<p class="page__sub">
				{i18n.t('files.pageSub', { n: data.documents.length, size: formatBytes(totalBytes) })}
			</p>
		</div>
		<div class="page__actions">
			<Button onclick={openUpload} data-testid="documents-upload">
				<HugeiconsIcon icon={CloudUploadIcon} size={16} />
				{i18n.t('files.upload')}
			</Button>
		</div>
	</div>

	{#if uploads && uploads.quotaBytes > 0}
		<div class="quota" data-testid="documents-quota">
			<span>
				{i18n.t('settings.uploadsUsage', {
					used: formatBytes(uploads.usedBytes),
					quota: formatBytes(uploads.quotaBytes)
				})}
			</span>
			<span class="quota__bar">
				<span style="width:{Math.min(100, (uploads.usedBytes / uploads.quotaBytes) * 100)}%"></span>
			</span>
		</div>
	{/if}

	<Tabs.Root bind:value={tab}>
		{#if screenshotsOn}
			<Tabs.List class="mb-4">
				<Tabs.Trigger value="docs">{i18n.t('documents.title')}</Tabs.Trigger>
				<Tabs.Trigger value="screenshots">{i18n.t('documents.tab.screenshots')}</Tabs.Trigger>
			</Tabs.List>
		{/if}

		<Tabs.Content value="docs">
			<div class="toolbar">
				<div class="toolbar__search">
					<HugeiconsIcon icon={Search01Icon} size={15} />
					<Input
						bind:value={search}
						placeholder={i18n.t('files.searchPlaceholder')}
						aria-label={i18n.t('files.searchPlaceholder')}
						class="border-none shadow-none focus-visible:ring-0"
					/>
				</div>
				<Select.Root type="single" bind:value={projectFilter} items={projectItems}>
					<Select.Trigger class="w-[180px]" aria-label={i18n.t('files.allProjects')}>
						{labelOf(projectItems, projectFilter)}
					</Select.Trigger>
					<Select.Content>
						{#each projectItems as item (item.value)}
							<Select.Item value={item.value} label={item.label} />
						{/each}
					</Select.Content>
				</Select.Root>
				<Select.Root type="single" bind:value={scope} items={scopeItems}>
					<Select.Trigger class="w-[170px]" aria-label={i18n.t('files.scopeMine')}>
						{labelOf(scopeItems, scope)}
					</Select.Trigger>
					<Select.Content>
						{#each scopeItems as item (item.value)}
							<Select.Item value={item.value} label={item.label} />
						{/each}
					</Select.Content>
				</Select.Root>
				<Select.Root type="single" bind:value={sort} items={sortItems}>
					<Select.Trigger class="w-[150px]" aria-label={i18n.t('files.sortNewest')}>
						{labelOf(sortItems, sort)}
					</Select.Trigger>
					<Select.Content>
						{#each sortItems as item (item.value)}
							<Select.Item value={item.value} label={item.label} />
						{/each}
					</Select.Content>
				</Select.Root>
				<ToggleGroup.Root
					type="single"
					variant="outline"
					value={view}
					onValueChange={(v) => v && (view = v as 'list' | 'grid')}
					aria-label={i18n.t('files.view')}
				>
					<ToggleGroup.Item value="list" aria-label={i18n.t('files.viewList')}>
						<HugeiconsIcon icon={ListViewIcon} size={15} />
					</ToggleGroup.Item>
					<ToggleGroup.Item value="grid" aria-label={i18n.t('files.viewGrid')}>
						<HugeiconsIcon icon={GridViewIcon} size={15} />
					</ToggleGroup.Item>
				</ToggleGroup.Root>
			</div>

			<ToggleGroup.Root
				type="single"
				variant="outline"
				size="sm"
				value={kind}
				onValueChange={(v) => v && (kind = v as typeof kind)}
				class="kinds"
				aria-label={i18n.t('documents.col.type')}
			>
				{#each kindItems as item (item.value)}
					<ToggleGroup.Item value={item.value}>{item.label}</ToggleGroup.Item>
				{/each}
			</ToggleGroup.Root>

			{#if filtered.length === 0}
				<div class="empty card">
					<HugeiconsIcon icon={CloudUploadIcon} size={32} strokeWidth={1.4} />
					<p class="empty__title">
						{data.documents.length === 0
							? i18n.t('documents.empty.title')
							: i18n.t('files.noMatch')}
					</p>
					<p>{i18n.t('files.emptyHint')}</p>
					{#if data.documents.length === 0}
						<Button onclick={openUpload}>{i18n.t('files.upload')}</Button>
					{/if}
				</div>
			{:else if view === 'list'}
				<div class="card scroll-x">
					<table class="table" style="min-width:640px">
						<thead>
							<tr>
								<th>{i18n.t('documents.col.file')}</th>
								<th>{i18n.t('files.colWhere')}</th>
								<th>{i18n.t('documents.col.size')}</th>
								<th>{i18n.t('documents.col.date')}</th>
								<th></th>
							</tr>
						</thead>
						<tbody>
							{#each filtered as doc (doc.id)}
								{const cust = $derived(customerOf(doc))}
								<tr class="doc-row" data-testid="document-row">
									<td>
										<button type="button" class="doc-open" onclick={() => (previewDoc = doc)}>
											<FileIcon mimeType={doc.mimeType} />
											<span class="doc-open__text">
												<span class="doc-open__name">{doc.filename}</span>
												{#if doc.uploader}<span class="doc-open__by">{doc.uploader}</span>{/if}
											</span>
										</button>
									</td>
									<td>
										<div class="where">
											{#if cust}<span class="avatar-box sm" style="background:{cust.color}">
													{cust.initials}
												</span>{/if}
											<div style="min-width:0">
												{#if doc.projectId}
													<a
														class="where__project"
														href={resolve('/(app)/projects/[id]', { id: doc.projectId })}
													>
														{doc.projectTitle ?? '—'}
													</a>
												{/if}
												<div class="where__entry">
													{#if doc.entryId}
														{doc.entryStartedAt
															? i18n.formatDate(new Date(doc.entryStartedAt))
															: ''}
														{doc.entryDescription ? `· ${doc.entryDescription}` : ''}
													{:else}
														{i18n.t('files.projectDocument')}
													{/if}
												</div>
											</div>
										</div>
									</td>
									<td class="mono">{formatBytes(doc.size)}</td>
									<td class="nowrap">{i18n.formatDate(new Date(doc.createdAt))}</td>
									<td style="text-align:right">
										<Button
											variant="ghost"
											size="icon-sm"
											href="/api/documents/{doc.id}?download"
											download={doc.filename}
											aria-label={i18n.t('common.download')}
										>
											<HugeiconsIcon icon={Download04Icon} size={14} />
										</Button>
									</td>
								</tr>
							{/each}
						</tbody>
					</table>
				</div>
			{:else}
				<div class="grid-view">
					{#each filtered as doc (doc.id)}
						<button
							type="button"
							class="tile"
							onclick={() => (previewDoc = doc)}
							data-testid="document-tile"
						>
							<span class="tile__thumb">
								{#if fileKind(doc.mimeType) === 'image' && doc.mimeType !== 'image/svg+xml'}
									<img src="/api/documents/{doc.id}" alt="" loading="lazy" />
								{:else}
									<FileIcon mimeType={doc.mimeType} size={22} />
								{/if}
							</span>
							<span class="tile__name">{doc.filename}</span>
							<span class="tile__meta">{doc.projectTitle ?? '—'} · {formatBytes(doc.size)}</span>
						</button>
					{/each}
				</div>
			{/if}
		</Tabs.Content>

		{#if screenshotsOn}
			<Tabs.Content value="screenshots">
				{#if tab === 'screenshots'}
					<ScreenshotsGallery {projects} {customers} />
				{/if}
			</Tabs.Content>
		{/if}
	</Tabs.Root>
</div>

<DocumentPreview bind:doc={previewDoc} list={filtered} onChanged={() => refreshAll()}>
	{#snippet context(doc)}
		{const row = $derived(data.documents.find((d) => d.id === doc.id))}
		{row?.projectTitle ?? ''}
		{#if row?.entryId}· {row.entryDescription || i18n.t('files.entry')}{/if}
	{/snippet}
</DocumentPreview>

<AppDialog bind:open={uploadOpen} title={i18n.t('files.upload')} maxWidth="sm:max-w-lg">
	<div class="field">
		<Label>{i18n.t('files.uploadTo')}</Label>
		<ToggleGroup.Root
			type="single"
			variant="outline"
			value={targetKind}
			onValueChange={(v) => v && (targetKind = v as 'project' | 'entry')}
		>
			<ToggleGroup.Item value="project">{i18n.t('files.toProject')}</ToggleGroup.Item>
			<ToggleGroup.Item value="entry" disabled={data.uploadEntries.length === 0}>
				{i18n.t('files.toEntry')}
			</ToggleGroup.Item>
		</ToggleGroup.Root>
	</div>
	{#if targetKind === 'project'}
		<div class="field">
			<Label for="up-project">{i18n.t('entry.project')}</Label>
			<Select.Root type="single" bind:value={targetProject} items={projectItems.slice(1)}>
				<Select.Trigger id="up-project" class="w-full">
					{labelOf(projectItems, targetProject) || i18n.t('entry.pickProject')}
				</Select.Trigger>
				<Select.Content>
					{#each projectItems.slice(1) as item (item.value)}
						<Select.Item value={item.value} label={item.label} />
					{/each}
				</Select.Content>
			</Select.Root>
		</div>
	{:else}
		<div class="field">
			<Label for="up-entry">{i18n.t('files.entry')}</Label>
			<Select.Root type="single" bind:value={targetEntry} items={entryItems}>
				<Select.Trigger id="up-entry" class="w-full">
					<span class="truncate">{labelOf(entryItems, targetEntry)}</span>
				</Select.Trigger>
				<Select.Content class="max-h-72">
					{#each entryItems as item (item.value)}
						<Select.Item value={item.value} label={item.label} />
					{/each}
				</Select.Content>
			</Select.Root>
			<p class="field-hint">{i18n.t('files.entryHint')}</p>
		</div>
	{/if}
	<div class="field">
		<AttachmentList
			documents={[]}
			{pending}
			onRemovePending={(key) => (pending = pending.filter((p) => p.key !== key))}
		/>
		<FileDropzone onFiles={stage} {disabledReason} maxBytes={uploads?.maxFileBytes ?? null} />
	</div>
	{#snippet footer()}
		<Button variant="outline" onclick={() => (uploadOpen = false)}>
			{i18n.t('common.cancel')}
		</Button>
		<Button
			onclick={runUpload}
			disabled={!target || uploading || !pending.some((p) => !p.error && p.progress === null)}
			data-testid="upload-submit"
		>
			{uploading ? i18n.t('documents.panel.uploading') : i18n.t('files.uploadNow')}
		</Button>
	{/snippet}
</AppDialog>

<style>
	.quota {
		display: flex;
		align-items: center;
		gap: 12px;
		font-size: 12px;
		color: var(--slate);
		margin-bottom: var(--s-4);
	}
	.quota__bar {
		flex: 1;
		max-width: 240px;
		height: 6px;
		border-radius: 999px;
		background: var(--bg-sub);
		overflow: hidden;
	}
	.quota__bar span {
		display: block;
		height: 100%;
		background: var(--wine);
	}
	.toolbar {
		display: flex;
		gap: 8px;
		flex-wrap: wrap;
		align-items: center;
		margin-bottom: 10px;
	}
	.toolbar__search {
		flex: 1;
		min-width: 200px;
		display: flex;
		align-items: center;
		gap: 4px;
		padding-left: 10px;
		border: 1px solid var(--line);
		border-radius: var(--r-3, 8px);
		background: var(--white);
		color: var(--slate);
	}
	:global(.kinds) {
		margin-bottom: var(--s-4);
		flex-wrap: wrap;
	}
	.empty {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 8px;
		padding: 56px 16px;
		color: var(--slate);
		font-size: 13px;
		text-align: center;
	}
	.empty__title {
		font-weight: 600;
		color: var(--ink);
		font-size: 15px;
		margin: 0;
	}
	.empty p {
		margin: 0;
	}
	.doc-open {
		display: flex;
		align-items: center;
		gap: 10px;
		border: none;
		background: none;
		padding: 0;
		cursor: pointer;
		text-align: left;
		min-width: 0;
	}
	.doc-open__text {
		display: flex;
		flex-direction: column;
		min-width: 0;
	}
	.doc-open__name {
		font-size: 13px;
		font-weight: 600;
		color: var(--ink);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		max-width: 320px;
	}
	.doc-open:hover .doc-open__name {
		color: var(--wine);
		text-decoration: underline;
	}
	.doc-open__by {
		font-size: 11px;
		color: var(--slate);
	}
	.where {
		display: flex;
		align-items: center;
		gap: 8px;
	}
	.where__project {
		font-size: 12px;
		font-weight: 600;
		color: var(--ink);
		text-decoration: none;
	}
	.where__project:hover {
		text-decoration: underline;
	}
	.where__entry {
		font-size: 11px;
		color: var(--slate);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		max-width: 260px;
	}
	.mono {
		font-family: var(--font-mono);
		font-size: 12px;
		color: var(--slate);
	}
	.nowrap {
		white-space: nowrap;
		font-size: 12px;
		color: var(--slate);
	}
	.grid-view {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(170px, 1fr));
		gap: 12px;
	}
	.tile {
		display: flex;
		flex-direction: column;
		gap: 4px;
		padding: 8px;
		border: 1px solid var(--line);
		border-radius: var(--r-3, 8px);
		background: var(--white);
		cursor: pointer;
		text-align: left;
		min-width: 0;
	}
	.tile:hover {
		border-color: var(--wine);
	}
	.tile__thumb {
		height: 110px;
		border-radius: 6px;
		background: var(--paper);
		display: flex;
		align-items: center;
		justify-content: center;
		overflow: hidden;
	}
	.tile__thumb img {
		width: 100%;
		height: 100%;
		object-fit: cover;
	}
	.tile__name {
		font-size: 12px;
		font-weight: 600;
		color: var(--ink);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.tile__meta {
		font-size: 11px;
		color: var(--slate);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
</style>
