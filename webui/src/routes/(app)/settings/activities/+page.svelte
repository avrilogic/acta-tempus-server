<script lang="ts">
	import { toast } from 'svelte-sonner';
	import { errorText } from '#lib/api.js';
	import { createActivity, deleteActivity, updateActivity } from '#lib/calls/master-data.js';
	import { createForm } from '#lib/form.js';
	import { refreshAll } from '#lib/refresh.svelte.js';
	import { ActivityFormSchema } from '#lib/schemas/activity.js';
	import AppDialog from '#lib/components/AppDialog.svelte';
	import AgentMarker from '#lib/components/agent/AgentMarker.svelte';
	import MasterDataHistory from '#lib/components/agent/MasterDataHistory.svelte';
	import { can } from '#lib/store/user.js';
	import ConfirmDialog from '#lib/components/ConfirmDialog.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import * as Form from '#lib/components/ui/form/index.js';
	import type { Activity } from '#lib/types.js';
	import { i18n } from '#lib/i18n/index.js';

	let { data } = $props();

	const COLOR_PRESETS = [
		'#2B6CB0',
		'#3D5A73',
		'#C0266B',
		'#2E7D5B',
		'#C58A12',
		'#A8312E',
		'#44546A',
		'#5B8FC4'
	];

	const draftOf = (activity: Activity | null) => ({
		name: activity?.name ?? '',
		color: activity?.color ?? '#2B6CB0'
	});

	let showModal = $state(false);
	let editActivity = $state.raw<Activity | null>(null);
	let deleteConfirm = $state.raw<Activity | null>(null);

	const activityFormApi = createForm(
		ActivityFormSchema,
		draftOf(null),
		async (activity) => {
			if (editActivity) await updateActivity(editActivity.id, activity);
			else await createActivity(activity);
			await refreshAll();
		},
		{ failed: 'name', done: () => (showModal = false) }
	);
	const { form: activityData, enhance: activityEnhance } = activityFormApi;

	/** `null`: a new one. */
	function openDialog(activity: Activity | null) {
		editActivity = activity;
		activityFormApi.reset({ data: draftOf(activity) });
		showModal = true;
	}

	async function remove() {
		if (!deleteConfirm) return;
		try {
			await deleteActivity(deleteConfirm.id);
			await refreshAll();
		} catch (err) {
			toast.error(errorText(err));
		}
	}
</script>

<div class="settings-page">
	<div class="section-head">
		<div>
			<h2 class="section-head__title">{i18n.t('nav.activities')}</h2>
			<p class="section-head__sub">
				{i18n.t('activities.subtitleCount', { n: data.activities.length })}
			</p>
		</div>
	</div>

	<div class="activity-grid">
		{#each data.activities as act (act.id)}
			<article class="activity-card" style="--act-color: {act.color}">
				<span class="activity-card__dot" aria-hidden="true"></span>
				<span class="activity-card__name">{act.name}</span>
				<AgentMarker via={act.agentVia} compact />
				<div class="activity-card__actions">
					<button
						type="button"
						class="activity-card__btn"
						title={i18n.t('common.edit')}
						onclick={() => openDialog(act)}
					>
						<svg
							width="13"
							height="13"
							viewBox="0 0 24 24"
							fill="none"
							stroke="currentColor"
							stroke-width="2"
						>
							<path d="M11 4H4a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7" />
							<path d="M18.5 2.5a2.121 2.121 0 0 1 3 3L12 15l-4 1 1-4 9.5-9.5z" />
						</svg>
					</button>
					<button
						type="button"
						class="activity-card__btn activity-card__btn--danger"
						title={i18n.t('common.delete')}
						onclick={() => (deleteConfirm = act)}
					>
						<svg
							width="13"
							height="13"
							viewBox="0 0 24 24"
							fill="none"
							stroke="currentColor"
							stroke-width="2"
						>
							<polyline points="3 6 5 6 21 6" />
							<path d="M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6" />
						</svg>
					</button>
				</div>
			</article>
		{/each}

		<button type="button" class="activity-card activity-card--add" onclick={() => openDialog(null)}>
			<svg
				width="16"
				height="16"
				viewBox="0 0 24 24"
				fill="none"
				stroke="currentColor"
				stroke-width="2"
			>
				<line x1="12" y1="5" x2="12" y2="19" /><line x1="5" y1="12" x2="19" y2="12" />
			</svg>
			<span>{i18n.t('activities.new')}</span>
		</button>
	</div>
</div>

<AppDialog
	bind:open={showModal}
	title={editActivity ? i18n.t('activities.editTitle') : i18n.t('activities.createTitle')}
	maxWidth="sm:max-w-md"
	wrapBody={false}
>
	<form class="app-dialog__form" method="POST" {@attach activityEnhance}>
		<div class="app-dialog__body form-stack">
			<Form.Field form={activityFormApi} name="name">
				<Form.Control>
					{#snippet children({ props })}
						<Form.Label>{i18n.t('customers.name')}</Form.Label>
						<Input
							{...props}
							id="act-name"
							bind:value={$activityData.name}
							placeholder={i18n.t('activities.namePlaceholder')}
						/>
					{/snippet}
				</Form.Control>
				<Form.FieldErrors />
			</Form.Field>
			<Form.Field form={activityFormApi} name="color">
				<Form.Control>
					{#snippet children({ props })}
						<Form.Label>{i18n.t('customers.color')}</Form.Label>
						<div class="activity-colors">
							{#each COLOR_PRESETS as preset (preset)}
								<button
									type="button"
									class={[
										'activity-colors__swatch',
										{ 'activity-colors__swatch--active': $activityData.color === preset }
									]}
									style="background: {preset}"
									title={preset}
									aria-label="Farbe {preset}"
									onclick={() => activityFormApi.form.update((d) => ({ ...d, color: preset }))}
								></button>
							{/each}
							<label class="activity-colors__custom" title={i18n.t('activities.colorCustom')}>
								<input
									{...props}
									type="color"
									bind:value={$activityData.color}
									aria-label={i18n.t('activities.colorCustom')}
								/>
							</label>
						</div>
					{/snippet}
				</Form.Control>
			</Form.Field>
			{#if editActivity}
				<MasterDataHistory
					entity="activity"
					id={editActivity.id}
					canRevert={$can('activities:manage')}
					onRestored={() => (showModal = false)}
				/>
			{/if}
		</div>
		<div class="app-dialog__footer flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
			<Button type="button" variant="outline" onclick={() => (showModal = false)}>
				{i18n.t('common.cancel')}
			</Button>
			<Button type="submit" variant="default">
				{editActivity ? i18n.t('common.save') : i18n.t('common.create')}
			</Button>
		</div>
	</form>
</AppDialog>

<ConfirmDialog
	open={deleteConfirm !== null}
	title={deleteConfirm ? i18n.t('activities.deleteTitle', { name: deleteConfirm.name }) : ''}
	description={i18n.t('activities.deleteBody')}
	onConfirm={remove}
	onCancel={() => (deleteConfirm = null)}
	onDone={() => (deleteConfirm = null)}
/>

<style>
	.activity-grid {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
		gap: var(--s-3);
		max-width: 960px;
	}

	.activity-card {
		display: flex;
		align-items: center;
		gap: var(--s-3);
		padding: 10px 12px;
		background: var(--white);
		border: 1px solid var(--line);
		border-left: 3px solid var(--act-color);
		border-radius: var(--r-2);
		min-height: 44px;
	}

	.activity-card:not(.activity-card--add):hover {
		border-color: var(--line-strong);
		box-shadow: var(--shadow-sm);
	}

	.activity-card__dot {
		width: 10px;
		height: 10px;
		border-radius: 50%;
		background: var(--act-color);
		flex-shrink: 0;
	}

	.activity-card__name {
		flex: 1;
		min-width: 0;
		font-size: 14px;
		font-weight: 600;
		color: var(--ink);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	.activity-card__actions {
		display: flex;
		gap: 4px;
		flex-shrink: 0;
	}

	.activity-card__btn {
		width: 28px;
		height: 28px;
		display: grid;
		place-items: center;
		border: none;
		border-radius: var(--r-2);
		background: transparent;
		color: var(--slate);
		cursor: pointer;
	}

	.activity-card__btn:hover {
		background: var(--paper);
		color: var(--ink);
	}

	.activity-card__btn--danger:hover {
		color: var(--danger);
		background: #fdf5f5;
	}

	.activity-card--add {
		justify-content: center;
		gap: var(--s-2);
		border-style: dashed;
		border-left-style: dashed;
		border-color: var(--line-strong);
		background: transparent;
		color: var(--slate);
		font-size: 13px;
		font-weight: 600;
		cursor: pointer;
	}

	.activity-card--add:hover {
		border-color: var(--wine);
		color: var(--wine);
		background: var(--wine-tint);
	}

	.activity-colors {
		display: flex;
		flex-wrap: wrap;
		gap: 8px;
		align-items: center;
	}

	.activity-colors__swatch {
		width: 28px;
		height: 28px;
		border-radius: var(--r-pill);
		border: 2px solid transparent;
		cursor: pointer;
		box-shadow: inset 0 0 0 1px rgba(0, 0, 0, 0.1);
	}

	.activity-colors__swatch--active {
		border-color: var(--ink);
		box-shadow:
			0 0 0 2px var(--white),
			0 0 0 3px var(--ink);
	}

	.activity-colors__custom {
		width: 28px;
		height: 28px;
		border-radius: var(--r-pill);
		border: 1px dashed var(--line-strong);
		overflow: hidden;
		cursor: pointer;
	}

	.activity-colors__custom input[type='color'] {
		width: 100%;
		height: 100%;
		padding: 0;
		border: none;
		cursor: pointer;
	}
</style>
