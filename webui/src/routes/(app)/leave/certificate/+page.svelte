<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { Button } from '#lib/components/ui/button/index.js';
	import { i18n } from '#lib/i18n/index.js';
	import { formatDayKey, formatDays } from '#lib/leave/format.js';

	/**
	 * Urlaubsbescheinigung (§ 6 (2) BUrlG, specs/010 FR-021, T029): the leave
	 * granted and paid out in one employment and year, to print and hand over
	 * at an exit. Opened from the leave account (?user=…&year=…&start=…).
	 */
	let { data } = $props();
	const c = $derived(data.certificate);

	const n = (v: number) => formatDays(v, i18n.locale);
	const d = (key: string) => formatDayKey(key, i18n.locale);
	const today = i18n.formatDate(new Date());

	function show(start: string) {
		const params = new URLSearchParams(page.url.search);
		params.set('start', start);
		return goto(`${resolve('/(app)/leave/certificate')}?${params}`, {
			replace: true,
			reset: false
		});
	}
</script>

<div class="page cert-page">
	<div class="page__header no-print">
		<div>
			<h1 class="page__title">{i18n.t('leave.certificate.title')}</h1>
			<p class="page__sub">{i18n.t('leave.certificate.sub')}</p>
		</div>
		<Button onclick={() => window.print()} data-testid="certificate-print">
			{i18n.t('leave.certificate.print')}
		</Button>
	</div>

	{#if c.employments.length > 1}
		<div class="cert-choose no-print">
			<span>{i18n.t('leave.certificate.employment')}</span>
			{#each c.employments as e (e.start)}
				<button
					type="button"
					class={{ active: c.employment?.start === e.start }}
					onclick={() => show(e.start)}
				>
					{e.employer || c.organization} · {d(e.start)}{e.end ? ` – ${d(e.end)}` : ''}
				</button>
			{/each}
		</div>
	{/if}
	<article class="cert card" data-testid="certificate">
		<h2>{i18n.t('leave.certificate.heading')}</h2>
		<p class="cert__law">{i18n.t('leave.certificate.law')}</p>
		<dl>
			<div>
				<dt>{i18n.t('leave.certificate.employer')}</dt>
				<dd>{c.employment?.employer || c.organization}</dd>
			</div>
			<div>
				<dt>{i18n.t('leave.certificate.employee')}</dt>
				<dd>{c.person}</dd>
			</div>
			<div>
				<dt>{i18n.t('leave.certificate.year')}</dt>
				<dd>{c.year}</dd>
			</div>
			{#if c.employment}
				<div>
					<dt>{i18n.t('leave.certificate.period')}</dt>
					<dd data-testid="certificate-period">
						{d(c.employment.from)} – {d(c.employment.to)}
					</dd>
				</div>
				<div>
					<dt>{i18n.t('leave.certificate.entitlement')}</dt>
					<dd>{n(c.employment.owed)}</dd>
				</div>
				<div class="cert__main">
					<dt>{i18n.t('leave.certificate.granted')}</dt>
					<dd data-testid="certificate-granted">{n(c.employment.granted)}</dd>
				</div>
				<div class="cert__main">
					<dt>{i18n.t('leave.certificate.paidOut')}</dt>
					<dd data-testid="certificate-paid">{n(c.employment.paidOut)}</dd>
				</div>
			{:else}
				<p class="muted">{i18n.t('leave.certificate.none', { year: c.year })}</p>
			{/if}
		</dl>
		<p class="cert__note">{i18n.t('leave.certificate.note')}</p>
		<div class="cert__sign">
			<div>
				<span class="cert__line">{today}</span>
				<span>{i18n.t('leave.certificate.placeDate')}</span>
			</div>
			<div>
				<span class="cert__line"></span>
				<span>{i18n.t('leave.certificate.signature')}</span>
			</div>
		</div>
	</article>
</div>

<style>
	.cert-page {
		max-width: 760px;
	}

	.cert-choose {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 6px;
		margin-bottom: 12px;
		font-size: 12px;
		color: var(--slate);
	}

	.cert-choose button {
		border: 1px solid var(--line);
		border-radius: 999px;
		background: var(--white);
		padding: 3px 10px;
		font-size: 12px;
		cursor: pointer;
	}

	.cert-choose button.active {
		border-color: var(--wine);
		color: var(--wine);
		font-weight: 700;
	}

	.cert {
		padding: 32px 36px;
		color: var(--ink);
	}

	.cert h2 {
		margin: 0;
		font-size: 22px;
		font-weight: 800;
	}

	.cert__law {
		margin: 4px 0 24px;
		font-size: 12px;
		color: var(--slate);
	}

	.cert dl {
		margin: 0;
		display: flex;
		flex-direction: column;
		gap: 10px;
	}

	.cert dl div {
		display: grid;
		grid-template-columns: 260px 1fr;
		gap: 12px;
		font-size: 14px;
	}

	.cert dt {
		color: var(--slate);
	}

	.cert dd {
		margin: 0;
		font-weight: 600;
	}

	.cert__main dd {
		font-size: 16px;
		font-weight: 800;
	}

	.cert__note {
		margin: 24px 0 40px;
		font-size: 12px;
		color: var(--slate);
	}

	.cert__sign {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 40px;
		font-size: 11px;
		color: var(--slate);
	}

	.cert__sign div {
		display: flex;
		flex-direction: column;
		gap: 4px;
	}

	.cert__line {
		min-height: 22px;
		border-bottom: 1px solid var(--ink);
		font-size: 13px;
		color: var(--ink);
	}

	.muted {
		color: var(--mute);
		font-size: 13px;
	}

	/* Only the certificate on paper. */
	@media print {
		:global(.sidebar),
		:global(.topbar),
		:global(.topbar__menu),
		:global(.nav-backdrop),
		:global([data-sonner-toaster]),
		.no-print {
			display: none !important;
		}

		:global(.app) {
			display: block !important;
			height: auto !important;
		}

		:global(.main) {
			overflow: visible !important;
			padding: 0 !important;
		}

		.cert {
			border: none;
			box-shadow: none;
			padding: 0;
		}
	}
</style>
