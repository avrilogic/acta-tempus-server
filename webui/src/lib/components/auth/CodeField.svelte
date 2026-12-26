<!-- The eight digits from a mail, and another mail when none has come. -->
<script lang="ts" generics="T extends Record<string, unknown>, U extends FormPath<T>">
	import type { FieldProps } from 'formsnap';
	import { toast } from 'svelte-sonner';
	import type { FormPath } from 'sveltekit-superforms';
	import { errorText } from '#lib/api.js';
	import FormInput from '#lib/components/FormInput.svelte';
	import { i18n } from '#lib/i18n/index.js';

	let {
		form,
		name,
		value = $bindable(),
		again
	}: Pick<FieldProps<T, U>, 'form' | 'name'> & {
		value: string;
		again: () => Promise<unknown>;
	} = $props();

	let busy = $state(false);

	async function sendAgain() {
		busy = true;
		try {
			await again();
			toast.success(i18n.t('auth.code.sentAgain'));
		} catch (err) {
			toast.error(errorText(err));
		} finally {
			busy = false;
		}
	}
</script>

<FormInput
	fieldClass=""
	{form}
	{name}
	label={i18n.t('auth.code.label')}
	bind:value
	inputmode="numeric"
	autocomplete="one-time-code"
	placeholder="1234 5678"
	class="font-mono tracking-widest"
/>
<p class="note">
	{i18n.t('auth.code.nothingCame')}
	<button type="button" class="textlink" disabled={busy} onclick={sendAgain}>
		{i18n.t('auth.code.again')}
	</button>
</p>
