<script lang="ts">
	import { tick } from 'svelte';
	import { toast } from 'svelte-sonner';
	import AppDialog from '#lib/components/AppDialog.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import * as Select from '#lib/components/ui/select/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { REPORT_KINDS, REPORT_LIMITS, type ReportKind } from '#lib/agent/report.js';
	import { noFill } from '#lib/no-fill.js';
	import { i18n } from '#lib/i18n/index.js';
	import { refreshAll } from '#lib/refresh.svelte.js';

	/**
	 * "Fehler melden" from the user menu (specs/014 US5, contracts/ui.md): kind,
	 * title, text and an optional screenshot — captured from the screen (one
	 * frame), pasted or chosen. The page and the browser travel along.
	 */
	let { open = $bindable(false) }: { open?: boolean } = $props();

	const IMAGE_TYPES = ['image/png', 'image/jpeg', 'image/webp'];

	let kind = $state<ReportKind>('bug');
	let title = $state('');
	let text = $state('');
	let shot = $state<Blob | null>(null);
	let preview = $state<string | null>(null);
	let capturing = $state(false);
	let busy = $state(false);
	let fileInput = $state<HTMLInputElement | null>(null);

	const canCapture = typeof navigator !== 'undefined' && !!navigator.mediaDevices?.getDisplayMedia;
	const kindItems = $derived(
		REPORT_KINDS.map((k) => ({ value: k, label: i18n.t(`agentReports.kind.${k}`) }))
	);
	const titleTooLong = $derived(title.trim().length > REPORT_LIMITS.title);
	const textTooLong = $derived(text.length > REPORT_LIMITS.text);
	const ready = $derived(
		title.trim().length > 0 && text.trim().length > 0 && !titleTooLong && !textTooLong
	);

	function setShot(blob: Blob | null) {
		if (preview) URL.revokeObjectURL(preview);
		shot = blob;
		preview = blob ? URL.createObjectURL(blob) : null;
	}

	function takeImage(blob: Blob) {
		if (!IMAGE_TYPES.includes(blob.type)) {
			toast.error(i18n.t('report.badType'));
			return;
		}
		if (blob.size > REPORT_LIMITS.screenshot) {
			toast.error(i18n.t('report.tooLarge'));
			return;
		}
		setShot(blob);
	}

	function reset() {
		kind = 'bug';
		title = '';
		text = '';
		setShot(null);
	}

	/** One frame of a tab or window the person picks; the dialog steps aside meanwhile. */
	async function capture() {
		capturing = true;
		await tick();
		// Let the dialog's closing animation finish, so it is not in the picture.
		await new Promise((r) => setTimeout(r, 250));
		let stream: MediaStream | null = null;
		try {
			stream = await navigator.mediaDevices.getDisplayMedia({
				video: { displaySurface: 'browser' },
				audio: false,
				// Chrome: offer this tab first.
				preferCurrentTab: true
			} as DisplayMediaStreamOptions);
			const video = document.createElement('video');
			video.srcObject = stream;
			video.muted = true;
			await video.play();
			// The sharing bar can shift the page for a moment.
			await new Promise((r) => setTimeout(r, 300));
			const canvas = document.createElement('canvas');
			canvas.width = video.videoWidth;
			canvas.height = video.videoHeight;
			canvas.getContext('2d')!.drawImage(video, 0, 0);
			video.pause();
			video.srcObject = null;
			const blob = await new Promise<Blob | null>((res) =>
				canvas.toBlob((b) => res(b), 'image/jpeg', 0.85)
			);
			if (blob) takeImage(blob);
		} catch (err) {
			// Declining the picker is no error.
			if (!(err instanceof Error && err.name === 'NotAllowedError')) {
				toast.error(i18n.t('report.captureFailed'));
			}
		} finally {
			stream?.getTracks().forEach((t) => t.stop());
			capturing = false;
		}
	}

	function onPaste(event: ClipboardEvent) {
		if (!open || capturing) return;
		const item = [...(event.clipboardData?.items ?? [])].find((i) => i.type.startsWith('image/'));
		const file = item?.getAsFile();
		if (!file) return;
		event.preventDefault();
		takeImage(file);
	}

	function onFile(event: Event) {
		const input = event.currentTarget as HTMLInputElement;
		const file = input.files?.[0];
		if (file) takeImage(file);
		input.value = '';
	}

	async function send() {
		if (!ready || busy) return;
		busy = true;
		try {
			const form = new FormData();
			form.set('kind', kind);
			form.set('title', title.trim());
			form.set('text', text);
			form.set('page', `${location.pathname}${location.search}`);
			if (shot) form.set('screenshot', shot, `screenshot.${shot.type.split('/')[1]}`);
			const res = await fetch('/api/reports', { method: 'POST', body: form });
			const body = await res.json().catch(() => null);
			if (!res.ok) {
				toast.error(body?.message ?? i18n.t('report.failed'));
				return;
			}
			toast.success(i18n.t('report.sent', { number: body.number }));
			reset();
			open = false;
			// "Deine Meldungen" and the superadmin's count show it at once.
			void refreshAll();
		} catch {
			toast.error(i18n.t('report.failed'));
		} finally {
			busy = false;
		}
	}
</script>

<svelte:window onpaste={onPaste} />

<AppDialog
	open={open && !capturing}
	onOpenChange={(next) => {
		if (!next && !capturing) open = false;
	}}
	maxWidth="sm:max-w-xl"
	title={i18n.t('report.title')}
>
	<div class="report" data-testid="report-dialog">
		<p class="intro">{i18n.t('report.intro')}</p>

		<div class="field">
			<Label>{i18n.t('report.kind')}</Label>
			<Select.Root type="single" bind:value={kind} items={kindItems}>
				<Select.Trigger class="w-full" data-testid="report-kind">
					{kindItems.find((k) => k.value === kind)?.label}
				</Select.Trigger>
				<Select.Content>
					{#each kindItems as item (item.value)}
						<Select.Item value={item.value} label={item.label} />
					{/each}
				</Select.Content>
			</Select.Root>
		</div>

		<div class="field">
			<Label for="report-title">{i18n.t('report.titleLabel')}</Label>
			<Input
				id="report-title"
				bind:value={title}
				maxlength={REPORT_LIMITS.title}
				placeholder={i18n.t('report.titlePlaceholder')}
				data-testid="report-title"
			/>
		</div>

		<div class="field">
			<Label for="report-text">{i18n.t('report.text')}</Label>
			<Textarea
				id="report-text"
				bind:value={text}
				rows={5}
				maxlength={REPORT_LIMITS.text}
				placeholder={i18n.t('report.textPlaceholder')}
				data-testid="report-text"
				{...noFill()}
			/>
		</div>

		<div class="field">
			<Label>{i18n.t('report.screenshot')}</Label>
			{#if preview}
				<div class="shot">
					<img src={preview} alt={i18n.t('report.screenshot')} data-testid="report-preview" />
					<Button
						variant="outline"
						size="sm"
						onclick={() => setShot(null)}
						data-testid="report-remove"
					>
						{i18n.t('report.remove')}
					</Button>
				</div>
			{:else}
				<div class="shot-actions">
					{#if canCapture}
						<Button variant="outline" size="sm" onclick={capture} data-testid="report-capture">
							{i18n.t('report.capture')}
						</Button>
					{/if}
					<Button
						variant="outline"
						size="sm"
						onclick={() => fileInput?.click()}
						data-testid="report-choose"
					>
						{i18n.t('report.choose')}
					</Button>
					<span class="hint">{i18n.t('report.pasteHint')}</span>
				</div>
			{/if}
			<input
				bind:this={fileInput}
				type="file"
				accept={IMAGE_TYPES.join(',')}
				hidden
				onchange={onFile}
				data-testid="report-file"
			/>
		</div>
	</div>

	{#snippet footer()}
		<Button variant="outline" onclick={() => (open = false)}>{i18n.t('common.cancel')}</Button>
		<Button disabled={!ready || busy} onclick={send} data-testid="report-send">
			{i18n.t('report.send')}
		</Button>
	{/snippet}
</AppDialog>

<style>
	.report {
		display: flex;
		flex-direction: column;
		gap: 14px;
	}
	.intro {
		margin: 0;
		color: var(--slate);
		font-size: 13px;
	}
	.field {
		display: flex;
		flex-direction: column;
		gap: 6px;
	}
	.shot {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 8px;
	}
	.shot img {
		max-width: 100%;
		max-height: 220px;
		border: 1px solid var(--line);
		border-radius: var(--r-2);
		object-fit: contain;
		background: var(--bg-soft, #f7f8fa);
	}
	.shot-actions {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 8px;
	}
	.hint {
		color: var(--slate);
		font-size: 12.5px;
	}
</style>
