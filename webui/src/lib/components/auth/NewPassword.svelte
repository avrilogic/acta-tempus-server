<!-- A new password, typed once and shown on request. -->
<script lang="ts" generics="T extends Record<string, unknown>, U extends FormPath<T>">
	import type { FieldProps } from 'formsnap';
	import type { FormPath } from 'sveltekit-superforms';
	import * as Form from '#lib/components/ui/form/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { i18n } from '#lib/i18n/index.js';

	let {
		form,
		name,
		label,
		value = $bindable()
	}: Pick<FieldProps<T, U>, 'form' | 'name'> & { label: string; value: string } = $props();

	let shown = $state(false);
</script>

<Form.Field {form} {name}>
	<Form.Control>
		{#snippet children({ props })}
			<Form.Label>{label}</Form.Label>
			<div class="password">
				<Input
					{...props}
					type={shown ? 'text' : 'password'}
					bind:value
					autocomplete="new-password"
					placeholder={i18n.t('auth.passwordMinPlaceholder')}
					class="pr-28"
				/>
				<button type="button" aria-pressed={shown} onclick={() => (shown = !shown)}>
					{shown ? i18n.t('auth.hidePassword') : i18n.t('auth.showPassword')}
				</button>
			</div>
		{/snippet}
	</Form.Control>
	<Form.FieldErrors />
</Form.Field>

<style>
	.password {
		position: relative;
	}
	button {
		position: absolute;
		top: 2px;
		right: 2px;
		height: 44px;
		padding: 0 14px;
		border: 0;
		background: none;
		color: #1a4f8a;
		font-size: 14px;
		font-weight: 600;
		cursor: pointer;
	}
</style>
