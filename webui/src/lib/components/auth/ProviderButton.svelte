<!-- To a sign-in provider and back (specs/020). -->
<script lang="ts">
	import { toast } from 'svelte-sonner';
	import { errorText } from '#lib/api.js';
	import { goToProvider, Wish } from '#lib/calls/providers.js';
	import { Button, type ButtonProps } from '#lib/components/ui/button/index.js';
	import { i18n } from '#lib/i18n/index.js';

	let {
		label,
		org,
		wish = Wish.SIGN_IN,
		backTo,
		variant = 'outline',
		text,
		class: className = 'provider'
	}: {
		/** The name of the provider. */
		label: string;
		/** The slug of the organisation whose provider it is. */
		org?: string;
		wish?: Wish;
		backTo?: string;
		variant?: ButtonProps['variant'];
		/** Instead of "Weiter mit …". */
		text?: string;
		class?: string;
	} = $props();

	let leaving = $state(false);

	async function leave() {
		leaving = true;
		try {
			await goToProvider(wish, { org, backTo });
		} catch (err) {
			toast.error(errorText(err));
			leaving = false;
		}
	}
</script>

<!-- Back from the provider with the browser's button: the page is as it was. -->
<svelte:window onpageshow={() => (leaving = false)} />

<Button
	type="button"
	{variant}
	class={className}
	disabled={leaving}
	onclick={leave}
	data-testid="provider"
>
	{text ?? i18n.t('auth.provider.go', { provider: label })}
</Button>
