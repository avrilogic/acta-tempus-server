<!-- A week as the app shows it, for the pages before the sign-in. It fills with
	what somebody types into the form beside it and says nothing of its own. -->
<script lang="ts">
	import { weekdayShortNames } from '#lib/i18n/format.js';
	import { i18n } from '#lib/i18n/index.js';

	let {
		title,
		total,
		rows
	}: {
		title: string;
		total: string;
		/** Without `days`: a seat nobody has taken yet. */
		rows: { name: string; days?: string[] }[];
	} = $props();

	const weekdays = $derived(weekdayShortNames(i18n.locale).slice(1, 6));
</script>

<div class="auth-sheet" aria-hidden="true" data-testid="week-sheet">
	<div class="top">
		<span class="title">{title}</span>
		<span>{total}</span>
	</div>
	<div class="line days">
		<span></span>
		{#each weekdays as day (day)}<span>{day}</span>{/each}
	</div>
	{#each rows as row, i (i)}
		<div class={['line', { free: !row.days }]}>
			<span class="name">{row.name}</span>
			{#each weekdays as day, d (day)}
				<span class={['cell', { booked: row.days?.[d] }]}>{row.days?.[d] ?? ''}</span>
			{/each}
		</div>
	{/each}
</div>

<style>
	.top {
		display: flex;
		justify-content: space-between;
		gap: 16px;
		padding-bottom: 12px;
		border-bottom: 1px solid var(--line);
		font: 700 17px/1.4 var(--display);
		white-space: nowrap;
	}
	.title {
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.line {
		display: grid;
		grid-template-columns: 132px repeat(5, minmax(0, 1fr));
		gap: 6px;
		min-height: 42px;
		margin-top: 6px;
		font-size: 13px;
	}
	.days {
		min-height: 0;
		padding: 10px 0 0;
		color: var(--slate);
	}
	.name {
		align-self: center;
		overflow: hidden;
		font-size: 14px;
		font-weight: 600;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.cell {
		display: flex;
		align-items: center;
		justify-content: center;
		border: 1px solid transparent;
		border-radius: 6px;
		background: var(--paper);
		color: var(--deep);
	}
	.booked {
		background: #e8f1fa;
	}
	.free .name {
		color: #5a6b80;
	}
	.free .cell {
		border: 1px dashed var(--field-line);
		background: none;
	}
</style>
