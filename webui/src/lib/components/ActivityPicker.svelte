<script lang="ts">
	import type { Activity } from '#lib/types.js';

	/** Activity chips of the entry and timer dialogs; a click on the chosen one keeps it. */
	let {
		activities,
		value = $bindable(),
		onChange
	}: {
		activities: Activity[];
		value: string | null;
		onChange?: (id: string) => void;
	} = $props();
</script>

<div style="display:flex;flex-wrap:wrap;gap:6px">
	{#each activities as act (act.id)}
		{const active = $derived(value === act.id)}
		<button
			type="button"
			aria-pressed={active}
			onclick={() => {
				value = act.id;
				onChange?.(act.id);
			}}
			style="height:30px;padding:0 12px;border-radius:var(--r-3);border:1px solid {active
				? act.color
				: 'var(--line)'};background:{active ? act.color + '22' : 'transparent'};color:{active
				? act.color
				: 'var(--slate)'};font-size:12px;font-weight:600;cursor:pointer;display:flex;align-items:center;gap:5px;transition:all 120ms"
		>
			<div style="width:7px;height:7px;border-radius:50%;background:{act.color}"></div>
			{act.name}
		</button>
	{/each}
</div>
