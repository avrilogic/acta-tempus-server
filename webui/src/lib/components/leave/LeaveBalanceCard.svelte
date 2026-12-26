<script lang="ts">
	import { i18n } from '#lib/i18n/index.js';
	import { leaveBalance } from '#lib/calls/leave.js';
	import { browserQuery } from '#lib/refresh.svelte.js';
	import { formatDayKey, formatDays } from '#lib/leave/format.js';
	import type { YearBalance } from '#lib/leave/balance.js';

	/**
	 * The leave balance of a year with the lines it is made of (specs/010 US2,
	 * FR-007): entitlement, carry-over, adjustments, taken, planned, available.
	 */
	let {
		userId,
		year: initialYear,
		onYearChange,
		plain = false
	}: {
		userId?: string;
		year?: number;
		/** A parent that shows the same year follows the card's arrows. */
		onYearChange?: (year: number) => void;
		/** Without the separator line above (inside a dialog). */
		plain?: boolean;
	} = $props();

	let year = $derived(initialYear ?? new Date().getFullYear());
	let open = $state(false);

	function step(delta: number) {
		year += delta;
		onYearChange?.(year);
	}

	const query = $derived(browserQuery(() => leaveBalance(year, userId).catch(() => null)));

	const n = (v: number) => formatDays(v, i18n.locale);
	const d = (key: string) => formatDayKey(key, i18n.locale);

	function employmentLines(b: YearBalance) {
		void i18n.locale;
		const lines: { text: string; sub?: boolean }[] = [];
		for (const e of b.entitlement.employments) {
			if (!e.hasAccount) continue;
			const head = i18n.t('leave.balance.employment', {
				employer: e.employer || i18n.t('leave.balance.employmentDefault'),
				start: d(e.start)
			});
			lines.push({
				text: e.end ? `${head} ${i18n.t('leave.balance.employmentEnd', { end: d(e.end) })}` : head
			});
			const rates = e.rates.map((r) =>
				i18n.t('leave.balance.rate', { days: n(r.days), from: d(r.from), to: d(r.to) })
			);
			if (e.rule === 'full') {
				lines.push({
					sub: true,
					text:
						e.rates.length > 1
							? i18n.t('leave.balance.fullRates', { rates: rates.join(', '), days: n(e.raw) })
							: i18n.t('leave.balance.full', { days: n(e.raw) })
				});
			} else {
				lines.push({
					sub: true,
					text:
						e.rates.length > 1
							? i18n.t('leave.balance.twelfthsMixed', { months: e.months, raw: n(e.raw) })
							: i18n.t('leave.balance.twelfths', {
									months: e.months,
									rate: n(e.rates[0]?.days ?? 0),
									raw: n(e.raw)
								})
				});
				lines.push({ sub: true, text: i18n.t(`leave.balance.reason.${e.reason}`) });
				if (e.roundedUp) {
					lines.push({ sub: true, text: i18n.t('leave.balance.roundedUp', { days: n(e.days) }) });
				}
			}
			if (e.previousEmployer > 0) {
				lines.push({
					sub: true,
					text: i18n.t('leave.balance.previousEmployer', {
						days: n(e.previousEmployer),
						owed: n(e.owed)
					})
				});
			}
		}
		return lines;
	}
</script>

<div class={['balance', { 'balance--plain': plain }]}>
	<div class="balance__head">
		<h4 class="balance__title">{i18n.t('leave.balance.title', { year })}</h4>
		<div class="balance__nav">
			<button type="button" aria-label={i18n.t('leave.balance.prevYear')} onclick={() => step(-1)}>
				‹
			</button>
			<button type="button" aria-label={i18n.t('leave.balance.nextYear')} onclick={() => step(1)}>
				›
			</button>
		</div>
	</div>

	<svelte:boundary>
		{const b = $derived(await query)}
		{#if !b}
			<p class="muted">{i18n.t('common.error')}</p>
		{:else if !b.hasAccount}
			<p class="muted">{i18n.t('leave.balance.noAccount', { year })}</p>
		{:else}
			<dl class="figures" data-testid="leave-balance">
				<div>
					<dt>{i18n.t('leave.balance.entitlement')}</dt>
					<dd>{n(b.entitlementDays)}</dd>
				</div>
				{#if b.carryIn !== 0}
					<div>
						<dt>
							{i18n.t('leave.balance.carry', { year: year - 1 })}
							{#if b.carryUntil}
								<span class="small">
									{i18n.t('leave.balance.carryUntil', { date: d(b.carryUntil) })}
								</span>
							{/if}
						</dt>
						<dd class={{ warn: b.carryExpired }}>{n(b.carryIn)}</dd>
					</div>
				{/if}
				{#if b.adjustmentsTotal !== 0}
					<div>
						<dt>{i18n.t('leave.balance.adjustments')}</dt>
						<dd>{n(b.adjustmentsTotal)}</dd>
					</div>
				{/if}
				<div>
					<dt>{i18n.t('leave.balance.taken')}</dt>
					<dd>{n(b.taken)}</dd>
				</div>
				<div>
					<dt>{i18n.t('leave.balance.planned')}</dt>
					<dd>{n(b.planned)}</dd>
				</div>
				{#if b.requested > 0}
					<div>
						<dt>{i18n.t('leave.balance.requested')}</dt>
						<dd>{n(b.requested)}</dd>
					</div>
				{/if}
				<div class="figures__total">
					<dt>{i18n.t('leave.balance.available')}</dt>
					<dd class={{ negative: b.available < 0 }} data-testid="leave-available">
						{n(b.available)}
					</dd>
				</div>
			</dl>

			<button type="button" class="explain-toggle" onclick={() => (open = !open)}>
				{open ? '▾' : '▸'}
				{i18n.t('leave.balance.explain')}
			</button>
			{#if open}
				<ul class="lines">
					{#if b.override}
						<li>
							{i18n.t('leave.balance.override', { days: n(b.override.days) })}
							{b.override.note ? `— ${b.override.note}` : ''}
							<span class="small">
								({i18n.t('leave.balance.overrideComputed', {
									days: n(b.entitlement.total)
								})})
							</span>
						</li>
					{/if}
					{#each employmentLines(b) as line, i (i)}
						<li class={{ sub: line.sub }}>{line.text}</li>
					{/each}
					{#if b.carryIn !== 0}
						<li>
							{i18n.t('leave.balance.carryLine', {
								year: year - 1,
								days: n(b.carryIn),
								used: n(b.carryUsed),
								left: n(b.carryLeft)
							})}
							{#if b.carryUntil}
								· {i18n.t('leave.balance.carryDeadline', { date: d(b.carryUntil) })}
							{/if}
							{#if b.carryInManual}
								<span class="small">({i18n.t('leave.balance.carryManual')})</span>
							{/if}
						</li>
						{#if b.carryExpired}
							<li class="warn">{i18n.t('leave.balance.carryExpired', { days: n(b.carryLeft) })}</li>
						{/if}
					{/if}
					{#each b.adjustments.filter((a) => a.kind !== 'previous_employer') as a (a.id)}
						<li>
							{i18n.t(`leave.adjustment.${a.kind}`)}: {n(a.days)}{a.note ? ` — ${a.note}` : ''}
						</li>
					{/each}
					{#if b.closureDays > 0}
						<li>{i18n.t('leave.balance.closureDays', { days: n(b.closureDays) })}</li>
					{/if}
				</ul>
				<p class="disclaimer">{i18n.t('leave.balance.disclaimer')}</p>
			{/if}
		{/if}
		{#snippet pending()}
			<p class="muted">{i18n.t('common.loading')}</p>
		{/snippet}
	</svelte:boundary>
</div>

<style>
	.balance {
		border-top: 1px solid var(--line);
		margin-top: 16px;
		padding-top: 16px;
	}

	.balance--plain {
		border-top: none;
		margin-top: 0;
		padding-top: 0;
	}

	.balance__head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		margin-bottom: 10px;
	}

	.balance__title {
		font-size: 13px;
		font-weight: 700;
		margin: 0;
	}

	.balance__nav button {
		background: none;
		border: 1px solid var(--line);
		border-radius: var(--r-2, 6px);
		width: 26px;
		height: 26px;
		cursor: pointer;
		color: var(--slate);
	}

	.figures {
		display: flex;
		flex-wrap: wrap;
		gap: 8px 24px;
		margin: 0;
	}

	.figures dt {
		font-size: 11px;
		color: var(--slate);
		margin: 0;
	}

	.figures dd {
		font-family: var(--font-mono);
		font-size: 18px;
		font-weight: 700;
		margin: 2px 0 0;
		color: var(--ink);
	}

	.figures__total dd {
		color: var(--wine);
	}

	.figures dd.negative,
	.warn {
		color: var(--danger);
	}

	.small {
		font-size: 11px;
		color: var(--mute);
	}

	.explain-toggle {
		margin-top: 12px;
		background: none;
		border: none;
		padding: 0;
		font-size: 12px;
		color: var(--slate);
		cursor: pointer;
	}

	.lines {
		margin: 8px 0 0;
		padding-left: 18px;
		font-size: 12px;
		color: var(--ink);
		line-height: 1.6;
	}

	.lines .sub {
		list-style: circle;
		margin-left: 14px;
		color: var(--slate);
	}

	.disclaimer,
	.muted {
		font-size: 11px;
		color: var(--mute);
		margin: 8px 0 0;
	}
</style>
