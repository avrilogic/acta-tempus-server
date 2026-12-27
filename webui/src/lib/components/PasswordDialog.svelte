<!-- Asks for the password of the account before something that opens or closes a
	way in. `withPassword()` runs the call with it; a wrong one is said here,
	everything else is the caller's. -->
<script lang="ts">
	import * as v from 'valibot';
	import { fieldErrors } from '#lib/api.js';
	import AppDialog from '#lib/components/AppDialog.svelte';
	import FormInput from '#lib/components/FormInput.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { createForm } from '#lib/form.js';
	import { i18n } from '#lib/i18n/index.js';

	/** An account without a password is not asked: its sign-in must be fresh. */
	let { hasPassword }: { hasPassword: boolean } = $props();

	type Run = (password: string) => Promise<unknown>;
	let current = $state.raw<{
		title: string;
		run: Run;
		done: (went: boolean) => void;
		failed: (err: unknown) => void;
	} | null>(null);

	/** False: thought better of it. */
	export async function withPassword(title: string, run: Run): Promise<boolean> {
		if (!hasPassword) {
			await run('');
			return true;
		}
		passwordForm.reset();
		return new Promise((done, failed) => (current = { title, run, done, failed }));
	}

	function close(went: boolean) {
		current?.done(went);
		current = null;
	}

	const passwordForm = createForm(
		v.object({ password: v.pipe(v.string(), v.minLength(1, 'validation.passwordRequired')) }),
		{ password: '' },
		async ({ password }) => {
			try {
				await current?.run(password);
				close(true);
			} catch (err) {
				if ('password' in fieldErrors(err)) throw err;
				current?.failed(err);
				current = null;
			}
		},
		{ id: 'confirm-password' }
	);
	const { form, enhance, submitting } = passwordForm;
</script>

{#if current}
	<AppDialog
		open
		title={current.title}
		maxWidth="sm:max-w-md"
		wrapBody={false}
		onOpenChange={(open) => !open && close(false)}
	>
		<form method="POST" class="app-dialog__form" {@attach enhance}>
			<div class="app-dialog__body">
				<FormInput
					form={passwordForm}
					name="password"
					type="password"
					label={i18n.t('confirmPassword.label')}
					bind:value={$form.password}
					autocomplete="current-password"
				/>
			</div>
			<div class="app-dialog__footer flex justify-end gap-3">
				<Button type="button" variant="outline" onclick={() => close(false)}>
					{i18n.t('common.cancel')}
				</Button>
				<Button type="submit" disabled={$submitting}>{i18n.t('confirmPassword.go')}</Button>
			</div>
		</form>
	</AppDialog>
{/if}
