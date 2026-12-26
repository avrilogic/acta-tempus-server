<script lang="ts">
	import { toast } from 'svelte-sonner';
	import AppDialog from '#lib/components/AppDialog.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import { errorMessage } from '#lib/api.js';
	import { decideLeave } from '#lib/calls/leave.js';
	import { refreshAll } from '#lib/refresh.svelte.js';
	import { i18n } from '#lib/i18n/index.js';
	import { formatDayKey } from '#lib/leave/format.js';
	import { leaveDaysLabel } from '#lib/leave-actions.js';

	/**
	 * Approve or decline one request (specs/010 US5, FR-016), from the team
	 * view or the list of open requests. A decline may carry a reason the
	 * person sees in the notification and in their year.
	 */
	let {
		request,
		onClose
	}: {
		request: {
			id: string;
			version: number;
			name: string;
			from: string;
			to: string;
			days?: number;
			note?: string;
		};
		onClose: () => void;
	} = $props();

	let reason = $state('');
	let busy = $state(false);

	async function decide(approve: boolean) {
		busy = true;
		try {
			await decideLeave(request, approve, approve ? '' : reason);
			toast.success(i18n.t(approve ? 'leave.decide.approved' : 'leave.decide.declined'));
			await refreshAll();
			onClose();
		} catch (err) {
			toast.error(errorMessage(err, i18n.t('leave.toast.failed')));
		} finally {
			busy = false;
		}
	}

	const d = (key: string) => formatDayKey(key, i18n.locale);
</script>

<AppDialog
	open={true}
	onOpenChange={(v) => {
		if (!v) onClose();
	}}
	title={i18n.t('leave.decide.title', { name: request.name })}
	maxWidth="sm:max-w-md"
	bodyClass="flex flex-col gap-3"
	footerClass="gap-3"
>
	<div data-testid="leave-decision" class="flex flex-col gap-3">
		<p class="period">
			{i18n.t('leave.decide.period', {
				from: d(request.from),
				to: d(request.to),
				days: request.days !== undefined ? leaveDaysLabel(request.days) : ''
			})}
		</p>
		{#if request.note}
			<p class="note">{i18n.t('leave.decide.note', { note: request.note })}</p>
		{/if}
		<div class="field">
			<Label for="decision-reason">{i18n.t('leave.decide.reason')}</Label>
			<Input id="decision-reason" bind:value={reason} maxlength={500} />
		</div>
	</div>
	{#snippet footer()}
		<Button
			variant="outline"
			class="text-[var(--danger)]"
			disabled={busy}
			data-testid="leave-decline"
			onclick={() => decide(false)}
		>
			{i18n.t('leave.decide.decline')}
		</Button>
		<Button disabled={busy} data-testid="leave-approve" onclick={() => decide(true)}>
			{i18n.t('leave.decide.approve')}
		</Button>
	{/snippet}
</AppDialog>

<style>
	.period {
		margin: 0;
		font-size: 14px;
		font-weight: 600;
		color: var(--ink);
	}

	.note {
		margin: 0;
		font-size: 13px;
		color: var(--slate);
	}
</style>
