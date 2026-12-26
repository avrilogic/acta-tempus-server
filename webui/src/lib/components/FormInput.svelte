<!-- A labelled text field of a `createForm` form, with what is wrong about it below. -->
<script lang="ts" generics="T extends Record<string, unknown>, U extends FormPath<T>">
	import type { FieldProps } from 'formsnap';
	import type { ComponentProps } from 'svelte';
	import type { FormPath } from 'sveltekit-superforms';
	import * as Form from '#lib/components/ui/form/index.js';
	import { Input } from '#lib/components/ui/input/index.js';

	let {
		form,
		name,
		label,
		id,
		fieldClass = 'field space-y-0',
		value = $bindable(),
		...input
	}: Pick<FieldProps<T, U>, 'form' | 'name'> & {
		label: string;
		id?: string;
		fieldClass?: string;
		value: string;
	} & Omit<ComponentProps<typeof Input>, 'form' | 'name' | 'id' | 'value' | 'type' | 'files'> & {
			type?: 'text' | 'email' | 'password';
		} = $props();
</script>

<Form.Field {form} {name} class={fieldClass}>
	<Form.Control {id}>
		{#snippet children({ props })}
			<Form.Label>{label}</Form.Label>
			<Input {...props} {...input} bind:value />
		{/snippet}
	</Form.Control>
	<Form.FieldErrors class="has-[div]:mb-2" />
</Form.Field>
