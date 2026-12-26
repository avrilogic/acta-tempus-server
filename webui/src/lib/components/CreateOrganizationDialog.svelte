<!-- A further team organisation of one's own (specs/023). -->
<script lang="ts">
	import { page } from '$app/state';
	import { createOrganization } from '#lib/calls/sign-up.js';
	import AppDialog from '#lib/components/AppDialog.svelte';
	import OrgNameFields from '#lib/components/auth/OrgNameFields.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { createForm } from '#lib/form.js';
	import { i18n } from '#lib/i18n/index.js';
	import { openOrganization } from '#lib/org-switch.js';
	import { NewOrganizationSchema } from '#lib/schemas/auth.js';

	let { open = $bindable(false) }: { open?: boolean } = $props();

	const orgForm = createForm(
		NewOrganizationSchema,
		{ orgName: '', orgSlug: '' },
		async ({ orgName, orgSlug }) => {
			await createOrganization(orgName, orgSlug);
			open = false;
			// The next thing is to bring the others in.
			await openOrganization('/settings/users');
		}
	);
	const { form, enhance, submitting } = orgForm;
</script>

<AppDialog bind:open title={i18n.t('org.new.title')} wrapBody={false}>
	<form class="app-dialog__form" method="POST" {@attach enhance}>
		<div class="app-dialog__body fields">
			<p>{i18n.t('org.new.hint')}</p>
			<OrgNameFields
				form={orgForm}
				orgHosts={page.data.me?.orgHosts ?? false}
				bind:name={$form.orgName}
				bind:slug={$form.orgSlug}
			/>
		</div>
		<div class="app-dialog__footer flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
			<Button type="button" variant="outline" onclick={() => (open = false)}>
				{i18n.t('common.cancel')}
			</Button>
			<Button type="submit" disabled={$submitting}>{i18n.t('org.new.create')}</Button>
		</div>
	</form>
</AppDialog>

<style>
	.fields {
		display: flex;
		flex-direction: column;
		gap: var(--s-3);
	}
	p {
		margin: 0;
		color: var(--slate);
		font-size: 13px;
	}
</style>
