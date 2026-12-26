<script lang="ts">
	import { toast } from 'svelte-sonner';
	import AppDialog from '#lib/components/AppDialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { confirmDialog } from '#lib/confirm.svelte.js';
	import { reportMarkdown, REPORT_LIMITS } from '#lib/agent/report.js';
	import { noFill } from '#lib/no-fill.js';
	import { errorMessage } from '#lib/api.js';
	import {
		deleteReport,
		getReport,
		setReportStatus,
		type Report,
		type ReportStatus
	} from '#lib/calls/agents.js';
	import { i18n, i18nFormat } from '#lib/i18n/index.js';

	/**
	 * One report for the superadmin (specs/014 contracts/ui.md): facts, the
	 * text, call and answer as plain text, a person's page, browser and
	 * screenshot (US5), the repeats, the forward to postgate with its answers
	 * (specs/016), and the actions. Nothing an agent, a person or postgate
	 * wrote is rendered as markup.
	 */
	let {
		id,
		onClose,
		onChanged
	}: { id: string; onClose: () => void; onChanged: () => void | Promise<void> } = $props();

	let report = $state.raw<Report | null>(null);
	let failed = $state(false);
	let note = $state('');
	let busy = $state(false);

	async function load() {
		try {
			report = await getReport(id);
			failed = false;
		} catch {
			failed = true;
		}
	}

	$effect(() => {
		void id;
		report = null;
		note = '';
		void load();
	});

	function when(ms: number) {
		const at = new Date(ms);
		return `${i18nFormat.formatDate(at, i18n.locale)} ${i18nFormat.formatTime(at, i18n.locale)}`;
	}

	async function setStatus(status: ReportStatus) {
		if (!report) return;
		busy = true;
		try {
			await setReportStatus(id, status, note.trim());
			toast.success(i18n.t('agentReports.saved'));
			note = '';
			await load();
			await onChanged();
		} catch (err) {
			toast.error(errorMessage(err, i18n.t('agentReports.failed')));
		} finally {
			busy = false;
		}
	}

	async function copy() {
		if (!report) return;
		try {
			await navigator.clipboard.writeText(reportMarkdown(report));
			toast.success(i18n.t('agentReports.copied'));
		} catch (err) {
			toast.error(errorMessage(err, i18n.t('agentReports.failed')));
		}
	}

	async function remove() {
		if (!report) return;
		const ok = await confirmDialog({
			title: i18n.t('agentReports.deleteConfirm', { number: report.number }),
			description: i18n.t('agentReports.deleteConfirmBody'),
			confirmLabel: i18n.t('agentReports.action.delete')
		});
		if (!ok) return;
		busy = true;
		try {
			await deleteReport(id);
			toast.success(i18n.t('agentReports.deleted'));
			await onChanged();
			onClose();
		} catch (err) {
			toast.error(errorMessage(err, i18n.t('agentReports.failed')));
		} finally {
			busy = false;
		}
	}

	const failedJob = $derived(report?.jobs.find((j) => j.lastError) ?? null);
</script>

<AppDialog
	open={true}
	onOpenChange={(open) => {
		if (!open) onClose();
	}}
	maxWidth="sm:max-w-3xl"
	title={report ? `#${report.number} · ${report.title}` : i18n.t('agentReports.title')}
>
	{#if failed}
		<p class="muted">{i18n.t('agentReports.failed')}</p>
	{:else if !report}
		<p class="muted">…</p>
	{:else}
		<div class="detail" data-testid="agent-report-detail" data-status={report.status}>
			<div class="facts">
				<Badge variant={report.kind === 'bug' ? 'destructive' : 'secondary'}>
					{i18n.t(`agentReports.kind.${report.kind}`)}
				</Badge>
				<Badge variant={report.status === 'open' ? 'default' : 'outline'}>
					{i18n.t(`agentReports.status.${report.status}`)}
				</Badge>
				<Badge variant="outline" data-testid="agent-report-source">
					{i18n.t(`agentReports.source.${report.source}`)}
				</Badge>
				{#if report.count > 1}
					<span>{i18n.t('agentReports.repeats', { count: report.count })}</span>
				{/if}
			</div>
			<dl class="grid">
				<dt>{i18n.t('agentReports.field.person')}</dt>
				<dd>{report.personName}</dd>
				{#if report.orgName}
					<dt>{i18n.t('agentReports.field.organisation')}</dt>
					<dd>{report.orgName}</dd>
				{/if}
				{#if report.keyName}
					<dt>{i18n.t('agentReports.field.key')}</dt>
					<dd>{report.keyName} <code>{report.keyPrefix}…</code></dd>
				{/if}
				{#if report.source === 'person'}
					{#if report.page}
						<dt>{i18n.t('agentReports.field.page')}</dt>
						<dd><code data-testid="agent-report-page">{report.page}</code></dd>
					{/if}
					{#if report.browser}
						<dt>{i18n.t('agentReports.field.browser')}</dt>
						<dd class="small">{report.browser}</dd>
					{/if}
				{:else}
					<dt>{i18n.t('agentReports.field.client')}</dt>
					<dd>{report.client}</dd>
				{/if}
				<dt>{i18n.t('agentReports.field.version')}</dt>
				<dd>{report.appVersion}</dd>
				<dt>{i18n.t('agentReports.field.first')}</dt>
				<dd>{when(report.createdAt)}</dd>
				{#if report.lastAt !== report.createdAt}
					<dt>{i18n.t('agentReports.field.last')}</dt>
					<dd>{when(report.lastAt)}</dd>
				{/if}
				{#if report.postgateNumber !== null}
					<dt>{i18n.t('agentReports.field.postgate')}</dt>
					<dd data-testid="agent-report-postgate">
						#{report.postgateNumber}{#if report.postgateDeletedAt}
							· {i18n.t('agentReports.postgateDeleted', {
								at: when(report.postgateDeletedAt)
							})}{/if}
					</dd>
				{/if}
				{#if report.giteaUrl}
					<dt>{i18n.t('agentReports.field.issue')}</dt>
					<dd>
						<!-- eslint-disable svelte/no-navigation-without-resolve -- the issue, outside the app -->
						<a
							href={report.giteaUrl}
							target="_blank"
							rel="noopener noreferrer"
							data-testid="agent-report-issue"
						>
							{report.giteaIssue !== null ? `#${report.giteaIssue}` : report.giteaUrl}
						</a>
						<!-- eslint-enable svelte/no-navigation-without-resolve -->
					</dd>
				{/if}
			</dl>

			{#if failedJob}
				<p class="forward forward--failed" data-testid="agent-report-forward">
					{i18n.t('agentReports.forwardError', { error: failedJob.lastError ?? '' })}
				</p>
			{:else if report.jobs.length > 0}
				<p class="forward" data-testid="agent-report-forward">
					{i18n.t('agentReports.forwardWaiting', {
						attempts: Math.max(...report.jobs.map((j) => j.attempts))
					})}
				</p>
			{/if}

			<p class="untrusted">
				{i18n.t(
					report.source === 'person' ? 'agentReports.untrustedPerson' : 'agentReports.untrusted'
				)}
			</p>

			<section>
				<h4>{i18n.t('agentReports.section.text')}</h4>
				<pre data-testid="agent-report-text">{report.text}</pre>
			</section>
			{#if report.screenshot}
				<section>
					<h4>{i18n.t('agentReports.section.screenshot')}</h4>
					<!-- eslint-disable svelte/no-navigation-without-resolve -- a file, not a page -->
					<a
						class="shot"
						href="/api/reports/{report.id}/screenshot"
						target="_blank"
						rel="noopener"
						title={i18n.t('agentReports.screenshotOpen')}
					>
						<img
							src="/api/reports/{report.id}/screenshot"
							alt={i18n.t('agentReports.section.screenshot')}
							data-testid="agent-report-screenshot"
						/>
					</a>
					<!-- eslint-enable svelte/no-navigation-without-resolve -->
				</section>
			{/if}
			{#if report.tool || report.arguments}
				<section>
					<h4>
						{i18n.t('agentReports.section.call')}{#if report.tool}: <code>{report.tool}</code>{/if}
					</h4>
					{#if report.arguments}<pre>{report.arguments}</pre>{/if}
				</section>
			{/if}
			{#if report.result}
				<section>
					<h4>{i18n.t('agentReports.section.result')}</h4>
					<pre data-testid="agent-report-result">{report.result}</pre>
				</section>
			{/if}

			{#if report.repeats.length > 0}
				<section data-testid="agent-report-repeats">
					<h4>{i18n.t('agentReports.section.repeats')}</h4>
					{#each report.repeats as send, i (i)}
						<div class="repeat">
							<div class="repeat__head">
								{i18n.t('agentReports.repeatAt', { at: when(send.at) })}
								{#if send.reopened}· {i18n.t('agentReports.repeatReopened')}{/if}
							</div>
							{#if send.text}<pre>{send.text}</pre>{/if}
							{#if send.tool || send.arguments}
								<div class="repeat__label">
									{i18n.t('agentReports.section.call')}{#if send.tool}: <code>
											{send.tool}
										</code>{/if}
								</div>
								{#if send.arguments}<pre>{send.arguments}</pre>{/if}
							{/if}
							{#if send.result}
								<div class="repeat__label">{i18n.t('agentReports.section.result')}</div>
								<pre>{send.result}</pre>
							{/if}
						</div>
					{/each}
				</section>
			{/if}

			{#if report.updates.length > 0}
				<section data-testid="agent-report-updates">
					<h4>{i18n.t('agentReports.section.updates')}</h4>
					{#each report.updates as update, i (i)}
						<div class="repeat" data-kind={update.kind}>
							<div class="repeat__head">
								{when(update.at)} ·
								{#if update.kind === 'reply'}
									{update.author
										? i18n.t('agentReports.update.replyFrom', { author: update.author })
										: i18n.t('agentReports.update.reply')}
								{:else if update.kind === 'status'}
									{i18n.t('agentReports.update.status', {
										status: i18n.t(`agentReports.status.${update.status}`)
									})}{#if update.author}&nbsp;· {update.author}{/if}
								{:else if update.kind === 'forwarded'}
									{i18n.t('agentReports.update.forwarded')}{#if update.issueUrl}:
										<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- the issue, outside the app -->
										<a href={update.issueUrl} target="_blank" rel="noopener noreferrer">
											{update.issueUrl}
										</a>{/if}
								{:else}
									{i18n.t('agentReports.update.deleted')}
								{/if}
							</div>
							{#if update.text}<pre>{update.text}</pre>{/if}
						</div>
					{/each}
				</section>
			{/if}

			{#if report.closedAt}
				<p class="closed" data-testid="agent-report-closed">
					{report.closedByName
						? i18n.t('agentReports.closedBy', {
								status: i18n.t(`agentReports.status.${report.status}`),
								at: when(report.closedAt),
								name: report.closedByName
							})
						: i18n.t('agentReports.closedByDevs', {
								status: i18n.t(`agentReports.status.${report.status}`),
								at: when(report.closedAt)
							})}
				</p>
			{/if}
			{#if report.note}
				<div class="note">
					<span class="note__label">{i18n.t('agentReports.lastNote')}</span>
					<pre data-testid="agent-report-note">{report.note}</pre>
				</div>
			{/if}

			{#if report.forwardConfigured}
				<p class="forward" data-testid="agent-report-local-status">
					{i18n.t('agentReports.localStatus')}
				</p>
			{/if}
			<div class="field">
				<Label for="agent-report-note">{i18n.t('agentReports.note')}</Label>
				<Textarea
					id="agent-report-note"
					rows={2}
					maxlength={REPORT_LIMITS.note}
					placeholder={i18n.t('agentReports.notePlaceholder')}
					bind:value={note}
					data-testid="agent-report-note-input"
					{...noFill()}
				/>
			</div>
		</div>
	{/if}

	{#snippet footer()}
		{#if report}
			<Button variant="ghost" disabled={busy} onclick={remove} data-testid="agent-report-delete">
				{i18n.t('agentReports.action.delete')}
			</Button>
			<Button variant="outline" disabled={busy} onclick={copy} data-testid="agent-report-copy">
				{i18n.t('agentReports.action.copy')}
			</Button>
			{#if report.status === 'open'}
				<Button
					variant="outline"
					disabled={busy}
					onclick={() => setStatus('discarded')}
					data-testid="agent-report-discard"
				>
					{i18n.t('agentReports.action.discard')}
				</Button>
				<Button disabled={busy} onclick={() => setStatus('done')} data-testid="agent-report-done">
					{i18n.t('agentReports.action.done')}
				</Button>
			{:else}
				<Button disabled={busy} onclick={() => setStatus('open')} data-testid="agent-report-reopen">
					{i18n.t('agentReports.action.reopen')}
				</Button>
			{/if}
		{/if}
	{/snippet}
</AppDialog>

<style>
	.detail {
		display: flex;
		flex-direction: column;
		gap: 14px;
		font-size: 14px;
	}
	.facts {
		display: flex;
		align-items: center;
		gap: 8px;
		color: var(--slate);
	}
	.grid {
		display: grid;
		grid-template-columns: max-content 1fr;
		gap: 4px 16px;
		margin: 0;
	}
	.grid dt {
		color: var(--slate);
	}
	.grid dd {
		margin: 0;
		overflow-wrap: anywhere;
	}
	.grid dd.small {
		font-size: 12.5px;
		color: var(--slate);
	}
	.shot {
		display: inline-block;
		max-width: 100%;
	}
	.shot img {
		display: block;
		max-width: 100%;
		max-height: 360px;
		border: 1px solid var(--line);
		border-radius: var(--r-3);
		object-fit: contain;
	}
	.untrusted {
		margin: 0;
		padding: 8px 12px;
		border-left: 3px solid var(--amber, #c58a12);
		background: var(--paper, #faf7f0);
		color: var(--slate);
		font-size: 13px;
	}
	h4 {
		margin: 0 0 6px;
		font-size: 13px;
		font-weight: 600;
		color: var(--slate);
	}
	pre {
		margin: 0;
		padding: 10px 12px;
		max-height: 320px;
		overflow: auto;
		border: 1px solid var(--line);
		border-radius: var(--r-3);
		background: var(--bg-soft, #f7f8fa);
		font-size: 12.5px;
		line-height: 1.5;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}
	.repeat {
		display: flex;
		flex-direction: column;
		gap: 6px;
		padding: 10px 0;
		border-top: 1px solid var(--line);
	}
	.repeat__head,
	.repeat__label {
		color: var(--slate);
		font-size: 13px;
	}
	.forward {
		margin: 0;
		color: var(--slate);
		font-size: 13px;
	}
	.forward--failed {
		color: var(--danger, #a8312e);
	}
	.closed {
		margin: 0;
		color: var(--slate);
		font-size: 13px;
	}
	.note {
		display: flex;
		flex-direction: column;
		gap: 4px;
	}
	.note__label {
		color: var(--slate);
		font-size: 13px;
	}
	.field {
		display: flex;
		flex-direction: column;
		gap: 6px;
	}
	.muted {
		color: var(--slate);
	}
</style>
