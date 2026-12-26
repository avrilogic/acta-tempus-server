<script lang="ts">
	import { untrack } from 'svelte';
	import AppDialog from '#lib/components/AppDialog.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import { DateInput } from '#lib/components/datetime/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import { i18n } from '#lib/i18n/index.js';
	import { moveEntry } from '#lib/entry-actions.js';
	import { onDay, toDateInput } from '#lib/datetime.js';
	import type { TimeEntry } from '#lib/types.js';

	/** "Pick a date…" of the entry menu: another day, same time of day (specs/009). */
	let { entry, onClose }: { entry: TimeEntry; onClose: () => void } = $props();

	let dateStr = $state(untrack(() => toDateInput(entry.startedAt)));
	let saving = $state(false);

	async function submit() {
		const [y, m, d] = dateStr.split('-').map(Number);
		if (![y, m, d].every(Number.isFinite)) return;
		saving = true;
		try {
			if (await moveEntry(entry, onDay(entry.startedAt, new Date(y, m - 1, d)))) onClose();
		} finally {
			saving = false;
		}
	}
</script>

<AppDialog
	open={true}
	onOpenChange={(v) => {
		if (!v) onClose();
	}}
	maxWidth="sm:max-w-sm"
	bodyClass="flex flex-col gap-4"
	footerClass="gap-3"
>
	{#snippet header()}
		<Dialog.Title class="text-base font-bold text-[var(--ink)]">
			{i18n.t('entryMenu.moveDialog.title')}
		</Dialog.Title>
	{/snippet}
	<p style="margin:0;font-size:13px;color:var(--slate)">{i18n.t('entryMenu.moveDialog.body')}</p>
	<div class="field">
		<Label for="move-entry-date">{i18n.t('entry.date')}</Label>
		<DateInput
			id="move-entry-date"
			bind:value={dateStr}
			required
			onkeydown={(e) => e.key === 'Enter' && submit()}
		/>
	</div>
	{#snippet footer()}
		<Button type="button" variant="outline" onclick={onClose}>{i18n.t('common.cancel')}</Button>
		<Button
			type="button"
			onclick={submit}
			disabled={saving || !dateStr}
			data-testid="move-entry-confirm"
		>
			{i18n.t('entryMenu.moveDialog.confirm')}
		</Button>
	{/snippet}
</AppDialog>
