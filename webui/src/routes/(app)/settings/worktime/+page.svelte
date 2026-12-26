<script lang="ts">
	import { untrack } from 'svelte';
	import { updateWorktimeSettings } from '#lib/calls/worktime.js';
	import { createForm } from '#lib/form.js';
	import { refreshAll } from '#lib/refresh.svelte.js';
	import { WorktimeSettingsSchema } from '#lib/schemas/worktime.js';
	import WorktimeFields from '#lib/components/WorktimeFields.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import LeaveSettingsCard from '#lib/components/leave/LeaveSettingsCard.svelte';
	import SpecialDaysPanel from '#lib/components/leave/SpecialDaysPanel.svelte';
	import RecordingSettingsCard from '#lib/components/worktime/RecordingSettingsCard.svelte';
	import HolidayRegionsPanel from '#lib/components/worktime/HolidayRegionsPanel.svelte';
	import { i18n } from '#lib/i18n/index.js';

	let { data } = $props();

	const org = $derived(data.organization);
	let settingsSaved = $state(false);

	const worktimeForm = createForm(
		WorktimeSettingsSchema,
		untrack(() => ({ weeklyHoursTarget: org.weeklyHoursTarget, workDays: org.workDays })),
		async (settings) => {
			await updateWorktimeSettings(settings);
			await refreshAll();
		},
		{
			done() {
				settingsSaved = true;
				setTimeout(() => (settingsSaved = false), 2000);
			}
		}
	);
	const { form, enhance, submitting } = worktimeForm;
</script>

<div class="settings-page">
	<div class="section-head">
		<div>
			<h2 class="section-head__title">{i18n.t('settings.worktime.title')}</h2>
			<p class="section-head__sub">{i18n.t('settings.worktime.subtitleOrg')}</p>
		</div>
	</div>

	<div class="settings-layout">
		<!-- Organisation default working time -->
		<div class="card">
			<div class="card__hd">
				<div>
					<h3 class="card__title">{i18n.t('settings.worktime.defaultsTitle')}</h3>
					<p class="card__sub">{i18n.t('settings.worktime.orgHint')}</p>
				</div>
			</div>
			<form method="POST" class="form-stack" {@attach enhance}>
				<WorktimeFields form={worktimeForm} formData={form} />

				<div class="form-actions" style="border-top:none;padding-top:0;margin-top:0">
					<Button type="submit" disabled={$submitting}>
						{$submitting ? i18n.t('settings.worktime.saving') : i18n.t('common.save')}
					</Button>
					{#if settingsSaved}
						<span style="font-size:12px;color:var(--success);font-weight:600">
							✓ {i18n.t('settings.saved')}
						</span>
					{/if}
				</div>
			</form>
		</div>

		<!-- Recording mode and work-time models (specs/012) -->
		<RecordingSettingsCard orgWorkDays={org.workDays} />

		<!-- Public holidays by region -->
		<HolidayRegionsPanel {...data.holidays} />

		<!-- Leave settings and special days (specs/010) -->
		<LeaveSettingsCard settings={org} />
		<SpecialDaysPanel specialDays={data.specialDays} members={data.members} />
	</div>
</div>
