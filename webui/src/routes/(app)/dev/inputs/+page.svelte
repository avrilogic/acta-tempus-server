<script lang="ts">
	import {
		DateInput,
		DateRangeInput,
		DateTimeInput,
		TimeInput
	} from '#lib/components/datetime/index.js';
	import { Label } from '#lib/components/ui/label/index.js';

	let date = $state('');
	let bounded = $state('2026-11-15');
	let disabledDate = $state('2026-11-19');
	let time = $state('');
	let dtDate = $state('');
	let dtTime = $state('');
	let from = $state('');
	let to = $state('');
	let halfStart = $state(false);
	let halfEnd = $state(false);

	const values = $derived({
		date,
		bounded,
		time,
		dtDate,
		dtTime,
		from,
		to,
		halfStart,
		halfEnd
	});
</script>

<svelte:head><title>Datums- und Zeitfelder</title></svelte:head>

<div class="dev-inputs">
	<h1>Datums- und Zeitfelder (specs/011)</h1>

	<div class="field">
		<Label for="dev-date">Datum</Label>
		<DateInput id="dev-date" bind:value={date} />
	</div>
	<div class="field">
		<Label for="dev-bounded">Datum zwischen 10.11. und 20.11.2026</Label>
		<DateInput id="dev-bounded" bind:value={bounded} min="2026-11-10" max="2026-11-20" required />
	</div>
	<div class="field">
		<Label for="dev-disabled">Gesperrt</Label>
		<DateInput id="dev-disabled" bind:value={disabledDate} disabled />
	</div>
	<div class="field">
		<Label for="dev-time">Uhrzeit</Label>
		<TimeInput id="dev-time" bind:value={time} />
	</div>
	<div class="field">
		<Label id="dev-dt-label" for="dev-dt">Beginn</Label>
		<DateTimeInput id="dev-dt" bind:date={dtDate} bind:time={dtTime} labelledby="dev-dt-label" />
	</div>
	<DateRangeInput
		bind:from
		bind:to
		bind:halfStart
		bind:halfEnd
		halfDays
		fromId="dev-from"
		toId="dev-to"
	/>

	<pre data-testid="dev-values">{JSON.stringify(values)}</pre>
</div>

<style>
	.dev-inputs {
		display: flex;
		flex-direction: column;
		gap: 16px;
		max-width: 520px;
		padding: 24px;
	}
	h1 {
		font-size: 18px;
		font-weight: 700;
	}
	pre {
		font-size: 12px;
		white-space: pre-wrap;
		color: var(--slate);
	}
</style>
