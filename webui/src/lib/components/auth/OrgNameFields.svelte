<!-- The name of a new organisation and the address that comes from it, while
	somebody types (specs/023). -->
<script lang="ts" generics="T extends { orgName: string; orgSlug: string }">
	import type { FieldProps } from 'formsnap';
	import { untrack } from 'svelte';
	import type { FormPath } from 'sveltekit-superforms';
	import { page } from '$app/state';
	import { checkAddress } from '#lib/calls/sign-up.js';
	import FormInput from '#lib/components/FormInput.svelte';
	import * as Form from '#lib/components/ui/form/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { i18n } from '#lib/i18n/index.js';
	import { aroundSlug } from '#lib/org-address.js';

	let {
		form,
		orgHosts,
		name = $bindable(),
		slug = $bindable()
	}: Pick<FieldProps<T, FormPath<T>>, 'form'> & {
		orgHosts: boolean;
		name: string;
		/** What is shown; empty (just typed): the server makes it from the name. */
		slug: string;
	} = $props();

	const around = $derived(aroundSlug(orgHosts, page.url));
	let editing = $state(false);
	let found = $state({ slug: '', problem: '' });

	// Every key press writes the whole form: only another text asks again.
	const askedName = $derived(name.trim());
	const askedSlug = $derived(editing ? slug.trim() : '');

	$effect(() => {
		const asked = { name: askedName, slug: askedSlug };
		if (!editing) untrack(() => (slug = '')); // the one shown so far belongs to another name
		if (!asked.name && !asked.slug) {
			found = { slug: '', problem: '' };
			return;
		}
		let stale = false;
		const timer = setTimeout(async () => {
			// Without an answer the sign-up itself says what is wrong.
			const answer = await checkAddress(asked.name, asked.slug).catch(() => null);
			if (!answer || stale) return;
			found = answer;
			if (!editing) slug = answer.slug;
		}, 250);
		return () => {
			stale = true;
			clearTimeout(timer);
		};
	});
</script>

<div class="org">
	<FormInput
		fieldClass=""
		{form}
		name={'orgName' as FormPath<T>}
		label={i18n.t('org.new.name')}
		bind:value={name}
		autocomplete="organization"
	/>
	<Form.Field {form} name={'orgSlug' as FormPath<T>}>
		{#snippet children({ errors })}
			{#if editing}
				<Form.Control>
					{#snippet children({ props })}
						<Form.Label>{i18n.t('org.new.address')}</Form.Label>
						<div class="around">
							{#if around.before}<span>{around.before}</span>{/if}
							<Input {...props} bind:value={slug} placeholder={found.slug} spellcheck="false" />
							{#if around.after}<span>{around.after}</span>{/if}
						</div>
					{/snippet}
				</Form.Control>
			{:else if found.slug}
				<p class="address" data-testid="new-address">
					{i18n.t('org.new.yourAddress')}
					{around.before}<strong>{found.slug}</strong>{around.after}
					<button type="button" class="textlink" onclick={() => (editing = true)}>
						{i18n.t('org.new.change')}
					</button>
				</p>
			{/if}
			{#if errors.length === 0 && found.problem}
				<p class="problem" role="status">{found.problem}</p>
			{/if}
			<Form.FieldErrors />
		{/snippet}
	</Form.Field>
</div>

<style>
	.org {
		display: flex;
		flex-direction: column;
		gap: 6px;
	}
	p {
		margin: 0;
		font-size: 14px;
	}
	.address {
		color: var(--slate);
		overflow-wrap: anywhere;
	}
	.address strong {
		color: var(--ink);
	}
	.problem {
		color: var(--danger);
		font-weight: 500;
	}
	.around {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 4px 8px;
	}
	.around :global(input) {
		flex: 1 1 140px;
		width: auto;
	}
	.around span {
		color: var(--slate);
		font-size: 14px;
	}
	.textlink {
		padding: 0;
		border: 0;
		background: none;
		color: var(--wine-deep);
		font: inherit;
		font-weight: 600;
		text-decoration: underline;
		cursor: pointer;
	}
</style>
