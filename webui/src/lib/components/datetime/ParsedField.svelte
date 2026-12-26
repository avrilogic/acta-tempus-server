<!-- The typing part of the own date and time fields (specs/011 D1–D4): a text
	field that reads what the user types through `parse`, takes complete forms
	on every keystroke and the rest on blur or Enter, rewrites the text in the
	app's format, steps with the arrow and page keys, echoes what the text
	will become and says what it cannot read. The picker button is rendered
	by the parent through `trigger`. -->
<script lang="ts">
	import { untrack, type Snippet } from 'svelte';
	import type { HTMLInputAttributes } from 'svelte/elements';
	import { Input } from '#lib/components/ui/input/index.js';
	import { i18n } from '#lib/i18n/index.js';
	import { noFill } from '#lib/no-fill.js';
	import { cn } from '#lib/utils.js';

	let {
		value = $bindable(''),
		id,
		disabled = false,
		invalid = false,
		label,
		placeholder,
		hint,
		unreadableText,
		inputmode,
		parse,
		isComplete,
		format,
		step,
		adornment,
		echoOf,
		ruleError = null,
		class: className,
		inputClass,
		onchange,
		onkeydown,
		onopen,
		trigger
	}: {
		value?: string;
		id: string;
		disabled?: boolean;
		invalid?: boolean;
		/** Accessible name when no `<Label for={id}>` names the field. */
		label?: string;
		placeholder: string;
		/** Visually hidden description: format and keys. */
		hint: string;
		/** Message when the text is no value. */
		unreadableText: string;
		inputmode: HTMLInputAttributes['inputmode'];
		/** Text → value; '' for empty, null for unreadable. */
		parse: (text: string) => string | null;
		/** A text that cannot grow into another value: taken while typing. */
		isComplete: (text: string) => boolean;
		/** Value → text shown in the field. */
		format: (value: string) => string;
		/** The value after a step key from `base` ('' when none), null for other keys. */
		step: (base: string, e: KeyboardEvent) => string | null;
		/** Short text at the right edge for a shown value (the weekday). */
		adornment?: (value: string) => string;
		/** What a typed text will become, shown under the field. */
		echoOf?: (value: string) => string;
		/** A rule the parent checks (range, end before start), shown like an error. */
		ruleError?: string | null;
		class?: string;
		inputClass?: string;
		onchange?: (value: string) => void;
		onkeydown?: (e: KeyboardEvent) => void;
		/** Alt + Arrow down: open the picker. */
		onopen?: () => void;
		trigger?: Snippet;
	} = $props();

	let text = $state(untrack(() => format(value)));
	let unreadable = $state(false);
	let focused = $state(false);
	/** The value this field last wrote or showed: anything else came from outside. */
	let shown = untrack(() => value);
	let shownLocale = untrack(() => i18n.locale);

	$effect.pre(() => {
		const v = value;
		const loc = i18n.locale;
		untrack(() => {
			if (v !== shown || (loc !== shownLocale && !focused)) {
				shown = v;
				shownLocale = loc;
				text = format(v);
				unreadable = false;
			}
		});
	});

	function emit(next: string) {
		if (next === value) return;
		shown = next;
		value = next;
		onchange?.(next);
	}

	/** Takes the text: on every keystroke only complete forms, on blur and Enter all of it. */
	function commit(full: boolean) {
		const t = text.trim();
		if (!full && t !== '' && !isComplete(t)) return;
		const parsed = parse(text);
		if (parsed === null) {
			if (!full) return;
			unreadable = true;
			emit('');
			return;
		}
		unreadable = false;
		emit(parsed);
		if (full) text = format(parsed);
	}

	function onKey(e: KeyboardEvent) {
		if (e.altKey && e.key === 'ArrowDown') {
			e.preventDefault();
			commit(true);
			onopen?.();
			return;
		}
		if (!e.altKey && !e.ctrlKey && !e.metaKey) {
			const next = step(parse(text) ?? '', e);
			if (next !== null) {
				e.preventDefault();
				unreadable = false;
				emit(next);
				text = format(next);
			} else if (e.key === 'Enter') {
				commit(true);
			}
		}
		onkeydown?.(e);
	}

	const valueShown = $derived(!!value && !unreadable && text.trim() === format(value));
	const side = $derived(valueShown && adornment ? adornment(value) : '');

	const echo = $derived.by(() => {
		if (!focused || valueShown || !echoOf) return '';
		const parsed = parse(text);
		return parsed ? echoOf(parsed) : '';
	});

	const message = $derived(unreadable ? unreadableText : (ruleError ?? null));

	const describedBy = $derived(
		[`${id}-hint`, echo ? `${id}-echo` : '', message ? `${id}-error` : ''].filter(Boolean).join(' ')
	);
</script>

<div class={cn('dt-field', className)}>
	<div class="dt-field__box">
		<Input
			{id}
			type="text"
			bind:value={text}
			{disabled}
			{placeholder}
			aria-label={label}
			aria-invalid={invalid || !!message ? 'true' : undefined}
			aria-describedby={describedBy}
			aria-keyshortcuts="Alt+ArrowDown"
			{inputmode}
			enterkeyhint="done"
			autocapitalize="off"
			autocorrect="off"
			spellcheck="false"
			class={cn('dt-field__input', side && 'dt-field__input--side', inputClass)}
			oninput={() => commit(false)}
			onfocus={() => (focused = true)}
			onblur={() => {
				focused = false;
				commit(true);
			}}
			onkeydown={onKey}
			{...noFill()}
		/>
		{#if side}<span class="dt-field__side" aria-hidden="true">{side}</span>{/if}
		{@render trigger?.()}
	</div>
	{#if echo}
		<output id="{id}-echo" for={id} class="dt-field__echo">→ {echo}</output>
	{/if}
	<div aria-live="polite">
		{#if message}<p id="{id}-error" class="dt-field__error">{message}</p>{/if}
	</div>
	<span id="{id}-hint" class="sr-only">{hint}</span>
</div>

<style>
	.dt-field {
		display: flex;
		flex-direction: column;
		min-width: 0;
	}
	.dt-field__box {
		position: relative;
		container-type: inline-size;
	}
	.dt-field__box :global(.dt-field__input) {
		padding-right: 2.5rem;
		font-variant-numeric: tabular-nums;
	}
	.dt-field__box :global(.dt-field__input--side) {
		padding-right: 4.5rem;
	}
	.dt-field__box :global(.dt-field__input[aria-invalid='true']) {
		border-color: var(--danger);
	}
	.dt-field__side {
		position: absolute;
		top: 50%;
		right: 2.5rem;
		transform: translateY(-50%);
		font-size: 12px;
		color: var(--mute);
		pointer-events: none;
	}
	.dt-field__echo {
		display: block;
		margin-top: 3px;
		font-size: 11px;
		color: var(--slate);
		font-variant-numeric: tabular-nums;
	}
	.dt-field__error {
		margin: 3px 0 0;
		font-size: 11px;
		color: var(--danger);
	}
	:global(.dt-field__button) {
		position: absolute;
		top: 50%;
		right: 3px;
		transform: translateY(-50%);
		display: inline-flex;
		align-items: center;
		justify-content: center;
		width: 32px;
		height: 32px;
		border-radius: var(--r-2);
		color: var(--slate);
	}
	:global(.dt-field__button:hover:not(:disabled)) {
		background: var(--paper);
		color: var(--ink);
	}
	:global(.dt-field__button:focus-visible) {
		outline: 2px solid var(--wine);
		outline-offset: -2px;
	}
	:global(.dt-field__button:disabled) {
		opacity: 0.5;
		cursor: not-allowed;
	}
	/* Too narrow for date, weekday and button: the weekday goes (the button names the date). */
	@container (max-width: 175px) {
		.dt-field__side {
			display: none;
		}
		.dt-field__box :global(.dt-field__input--side) {
			padding-right: 2.5rem;
		}
	}
</style>
