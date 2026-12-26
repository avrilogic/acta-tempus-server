<!-- "Was ist neu": the released versions from CHANGELOG.md, newest first, and
	the version this build runs (docu/release.md). Text only, never markup. -->
<script lang="ts">
	import { i18n, i18nFormat } from '#lib/i18n/index.js';
	import { releaseOf, type ChangelogSpan } from '#lib/changelog.js';

	let { data } = $props();

	const running = releaseOf(__APP_VERSION__);

	function dateLabel(date: string | null): string {
		if (!date) return '';
		const [y, m, d] = date.split('-').map(Number);
		return i18nFormat.formatDate(new Date(y, m - 1, d), i18n.locale);
	}
</script>

{#snippet spans(parts: ChangelogSpan[])}
	{#each parts as part, i (i)}
		{#if part.strong}<strong>{part.text}</strong>{:else if part.code}<code>
				{part.text}
			</code>{:else}{part.text}{/if}
	{/each}
{/snippet}

<div class="page changelog">
	<div class="page__header">
		<div>
			<h1 class="page__title">{i18n.t('changelog.title')}</h1>
			<p class="page__sub" data-testid="changelog-running">
				{i18n.t('changelog.running', { version: __APP_VERSION__ })}
			</p>
		</div>
	</div>

	{#each data.versions as v (v.version)}
		<section class="changelog__version" data-testid="changelog-version" data-version={v.version}>
			<header class="changelog__head">
				<h2 class="changelog__number">{v.version}</h2>
				{#if v.date}<span class="changelog__date">{dateLabel(v.date)}</span>{/if}
				{#if v.version === running}
					<span class="changelog__badge">{i18n.t('changelog.installed')}</span>
				{/if}
			</header>
			{#each v.sections as section, s (s)}
				{#if section.title}<h3 class="changelog__section">{section.title}</h3>{/if}
				<ul class="changelog__items">
					{#each section.items as item, k (k)}
						<li>{@render spans(item)}</li>
					{/each}
				</ul>
			{/each}
		</section>
	{:else}
		<p class="page__sub">{i18n.t('changelog.empty')}</p>
	{/each}
</div>

<style>
	.changelog {
		max-width: 820px;
	}
	.changelog__version {
		border: 1px solid var(--line);
		border-radius: 12px;
		background: var(--color-card);
		padding: 20px 24px;
		margin-bottom: 16px;
	}
	.changelog__head {
		display: flex;
		align-items: baseline;
		gap: 12px;
		flex-wrap: wrap;
		margin-bottom: 4px;
	}
	.changelog__number {
		margin: 0;
		font-size: 20px;
		font-weight: 700;
		color: var(--ink);
	}
	.changelog__date {
		color: var(--slate);
		font-size: 13px;
	}
	.changelog__badge {
		font-size: 11px;
		font-weight: 600;
		text-transform: uppercase;
		letter-spacing: 0.04em;
		padding: 2px 8px;
		border-radius: 999px;
		background: color-mix(in srgb, var(--wine) 12%, transparent);
		color: var(--wine);
	}
	.changelog__section {
		margin: 14px 0 6px;
		font-size: 13px;
		font-weight: 600;
		text-transform: uppercase;
		letter-spacing: 0.04em;
		color: var(--slate);
	}
	.changelog__items {
		margin: 0;
		padding-left: 20px;
		list-style: disc;
		display: grid;
		gap: 6px;
		color: var(--ink);
		font-size: 14px;
		line-height: 1.55;
	}
	.changelog__items code {
		font-size: 12.5px;
		padding: 1px 5px;
		border-radius: 4px;
		background: var(--bg-2);
	}
</style>
