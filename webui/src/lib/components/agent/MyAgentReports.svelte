<script lang="ts">
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { listMyReports } from '#lib/calls/agents.js';
	import { browserQuery } from '#lib/refresh.svelte.js';
	import { i18n, i18nFormat } from '#lib/i18n/index.js';

	/**
	 * What the person reported from the user menu and what agents reported
	 * with their keys (specs/014 US4, US5 FR-051): visible to the person, so
	 * it is clear what left the time tracking, with the developers' answers
	 * from postgate (specs/016 FR-009). Hidden while there is none.
	 */
	const mine = $derived(browserQuery(listMyReports));

	function when(ms: number) {
		const at = new Date(ms);
		return `${i18nFormat.formatDate(at, i18n.locale)} ${i18nFormat.formatTime(at, i18n.locale)}`;
	}
</script>

<svelte:boundary>
	{const reports = $derived(await mine)}
	{#if reports.length > 0}
		<section class="card" id="my-agent-reports" data-testid="my-agent-reports">
			<div class="card__hd">
				<div>
					<h3 class="card__title">{i18n.t('agentReports.mine.title')}</h3>
					<p class="card__sub">{i18n.t('agentReports.mine.intro')}</p>
				</div>
			</div>
			<ul class="reports">
				{#each reports as r (r.id)}
					<li>
						<details data-testid="my-agent-report" data-number={r.number}>
							<summary>
								<span class="number">#{r.number}</span>
								<Badge variant={r.kind === 'bug' ? 'destructive' : 'secondary'}>
									{i18n.t(`agentReports.kind.${r.kind}`)}
								</Badge>
								<span class="title">{r.title}</span>
								<Badge variant={r.status === 'open' ? 'default' : 'outline'}>
									{i18n.t(`agentReports.status.${r.status}`)}
								</Badge>
								<span class="meta">
									{r.keyName
										? i18n.t('agentReports.mine.key', { name: r.keyName })
										: i18n.t('agentReports.mine.self')} · {when(r.createdAt)}{#if r.count > 1}
										&nbsp;· {i18n.t('agentReports.repeats', { count: r.count })}{/if}
								</span>
							</summary>
							<div class="body">
								{#if r.page}
									<div class="label">
										{i18n.t('agentReports.field.page')}: <code>{r.page}</code>
									</div>
								{/if}
								<pre>{r.text}</pre>
								{#if r.screenshot}
									<!-- eslint-disable svelte/no-navigation-without-resolve -- a file, not a page -->
									<a
										class="shot"
										href="/api/reports/{r.id}/screenshot"
										target="_blank"
										rel="noopener"
										data-testid="my-agent-report-screenshot"
									>
										<img
											src="/api/reports/{r.id}/screenshot"
											alt={i18n.t('agentReports.section.screenshot')}
											loading="lazy"
										/>
									</a>
									<!-- eslint-enable svelte/no-navigation-without-resolve -->
								{/if}
								{#if r.tool || r.arguments}
									<div class="label">
										{i18n.t('agentReports.section.call')}{#if r.tool}: <code>{r.tool}</code>{/if}
									</div>
									{#if r.arguments}<pre>{r.arguments}</pre>{/if}
								{/if}
								{#if r.result}
									<div class="label">{i18n.t('agentReports.section.result')}</div>
									<pre>{r.result}</pre>
								{/if}
								{#if r.updates.length > 0}
									<div class="updates" data-testid="my-agent-report-updates">
										<div class="label">{i18n.t('agentReports.section.updates')}</div>
										{#each r.updates as update, i (i)}
											<div class="update" data-kind={update.kind}>
												<div class="label">
													{when(update.at)} ·
													{#if update.kind === 'reply'}
														{update.author
															? i18n.t('agentReports.update.replyFrom', { author: update.author })
															: i18n.t('agentReports.update.reply')}
													{:else if update.kind === 'status'}
														{i18n.t('agentReports.update.status', {
															status: i18n.t(`agentReports.status.${update.status}`)
														})}
													{:else if update.kind === 'forwarded'}
														{i18n.t('agentReports.update.forwarded')}
													{:else}
														{i18n.t('agentReports.update.deleted')}
													{/if}
												</div>
												{#if update.text}<pre>{update.text}</pre>{/if}
											</div>
										{/each}
									</div>
								{/if}
							</div>
						</details>
					</li>
				{/each}
			</ul>
		</section>
	{/if}

	{#snippet pending()}{/snippet}
	{#snippet failed()}{/snippet}
</svelte:boundary>

<style>
	.reports {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.reports li + li {
		border-top: 1px solid var(--line);
	}
	summary {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 6px 10px;
		padding: 10px 0;
		cursor: pointer;
	}
	.number {
		color: var(--slate);
		font-weight: 600;
		font-variant-numeric: tabular-nums;
	}
	.title {
		font-weight: 600;
		overflow-wrap: anywhere;
	}
	.meta {
		color: var(--slate);
		font-size: 12.5px;
	}
	.body {
		display: flex;
		flex-direction: column;
		gap: 6px;
		padding-bottom: 12px;
	}
	.label {
		color: var(--slate);
		font-size: 13px;
	}
	.updates,
	.update {
		display: flex;
		flex-direction: column;
		gap: 6px;
	}
	.updates {
		margin-top: 6px;
	}
	.shot img {
		display: block;
		max-width: min(100%, 360px);
		max-height: 220px;
		border: 1px solid var(--line);
		border-radius: var(--r-3);
		object-fit: contain;
	}
	pre {
		margin: 0;
		padding: 8px 10px;
		max-height: 240px;
		overflow: auto;
		border: 1px solid var(--line);
		border-radius: var(--r-3);
		background: var(--bg-soft, #f7f8fa);
		font-size: 12.5px;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}
</style>
