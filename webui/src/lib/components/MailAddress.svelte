<!-- /profile/notifications: news goes to an address once a code has shown that it is
	theirs (specs/027). -->
<script lang="ts">
	import { toast } from 'svelte-sonner';
	import { errorText } from '#lib/api.js';
	import { confirmAddress, sendAddressCode } from '#lib/calls/notifications.js';
	import CodeField from '#lib/components/auth/CodeField.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { createForm } from '#lib/form.js';
	import { i18n } from '#lib/i18n/index.js';
	import { AddressCodeSchema } from '#lib/schemas/notifications.js';

	let { address, confirmed = $bindable() }: { address: string; confirmed: boolean } = $props();

	let sent = $state(false);
	let busy = $state(false);

	const codeForm = createForm(AddressCodeSchema, { code: '' }, ({ code }) => confirmAddress(code), {
		failed: 'code',
		done: () => {
			confirmed = true;
			toast.success(i18n.t('notifications.mail.confirmed'));
		}
	});
	const { form, enhance, submitting } = codeForm;

	async function send() {
		busy = true;
		try {
			await sendAddressCode();
			sent = true;
		} catch (err) {
			toast.error(errorText(err));
		} finally {
			busy = false;
		}
	}
</script>

{#if confirmed}
	<p>{i18n.t('notifications.mail.to', { email: address })}</p>
{:else if sent}
	<form method="POST" {@attach enhance} data-testid="address-code">
		<p>{i18n.t('auth.code.sent', { email: address })}</p>
		<div class="code">
			<CodeField form={codeForm} name="code" bind:value={$form.code} again={sendAddressCode} />
			<Button type="submit" disabled={$submitting}>{i18n.t('notifications.mail.confirm')}</Button>
		</div>
	</form>
{:else}
	<div class="ask">
		<p>{i18n.t('notifications.mail.unconfirmed', { email: address })}</p>
		<Button type="button" disabled={busy} onclick={send}>
			{i18n.t('notifications.mail.sendCode')}
		</Button>
	</div>
{/if}

<style>
	p {
		margin: 0;
		font-size: 13px;
		overflow-wrap: anywhere;
	}
	.ask {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--s-3) var(--s-4);
		padding: var(--s-3) var(--s-4);
		border: 1px solid var(--line);
		border-radius: 8px;
		background: var(--paper);
	}
	.ask p {
		flex: 1 1 260px;
	}
	.code {
		max-width: 340px;
		margin-top: var(--s-3);
	}
	.code :global(.note) {
		font-size: 12px;
		color: var(--slate);
		margin: 6px 0 var(--s-3);
	}
	.code :global(.textlink) {
		text-decoration: underline;
	}
</style>
