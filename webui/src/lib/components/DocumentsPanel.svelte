<!-- Attachments of one time entry in a side sheet (opened from entry lists). -->
<script lang="ts">
	import { page } from '$app/state';
	import * as Sheet from '#lib/components/ui/sheet/index.js';
	import AttachmentsSection from '#lib/components/files/AttachmentsSection.svelte';
	import type { TimeEntry } from '#lib/types.js';
	import { i18n } from '#lib/i18n/index.js';

	let {
		entry,
		onClose
	}: {
		entry: TimeEntry;
		onClose: () => void;
	} = $props();

	type Named = { id: string; title?: string };
	const project = $derived(
		((page.data as { projects?: Named[] }).projects ?? []).find((p) => p.id === entry.projectId)
	);
	const when = $derived(
		`${i18n.formatDate(new Date(entry.startedAt))} · ${i18n.formatHoursShort(entry.durationSec)} h`
	);
</script>

<Sheet.Root
	open={true}
	onOpenChange={(open) => {
		if (!open) onClose();
	}}
>
	<Sheet.Content side="right" class="w-full gap-0 p-0 sm:max-w-lg">
		<Sheet.Header class="border-b border-[var(--line)] px-5 py-4">
			<div class="eyebrow">{i18n.t('documents.panel.title')}</div>
			<Sheet.Title class="truncate text-base text-[var(--ink)]">
				{entry.description || project?.title || i18n.t('documents.panel.entryFallback')}
			</Sheet.Title>
			<Sheet.Description>{project?.title ?? ''} · {when}</Sheet.Description>
		</Sheet.Header>
		<div class="overflow-y-auto px-5 py-4">
			<AttachmentsSection
				target={{ entryId: entry.id }}
				emptyText={i18n.t('documents.panel.empty')}
			/>
		</div>
	</Sheet.Content>
</Sheet.Root>
