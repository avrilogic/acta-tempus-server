<script lang="ts">
	import { untrack } from 'svelte';
	import { toast } from 'svelte-sonner';
	import { saveNotificationPrefs } from '#lib/calls/notifications.js';
	import { createForm } from '#lib/form.js';
	import * as Form from '#lib/components/ui/form/index.js';
	import * as Select from '#lib/components/ui/select/index.js';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { NotificationPrefsSchema } from '#lib/schemas/notifications.js';
	import type { NotificationPrefs } from '#lib/notifications.js';
	import { desktopNotifications } from '#lib/notifications.svelte.js';
	import { i18n } from '#lib/i18n/index.js';

	let { data } = $props();

	const prefsForm = createForm(
		NotificationPrefsSchema,
		untrack(() => data.prefs),
		saveNotificationPrefs,
		{ done: () => toast.success(i18n.t('notifications.prefsSaved')) }
	);
	const { form, enhance, submitting } = prefsForm;

	type Field = Exclude<keyof NotificationPrefs, 'timerHours'>;
	const groups: { title: string; fields: Field[] }[] = $derived.by(() => {
		void i18n.locale;
		return [
			{ title: i18n.t('notifications.group.work'), fields: ['team', 'leave', 'entries', 'budget'] },
			{
				title: i18n.t('notifications.group.reminders'),
				fields: ['reminderTimer', 'reminderAttendance', 'reminderMissingTime']
			}
		];
	});

	const hourItems = Array.from({ length: 12 }, (_, i) => i + 1).map((h) => ({
		value: String(h),
		label: String(h)
	}));

	// Desktop notifications are a choice per browser (localStorage + permission).
	let desktop = $state(false);
	let desktopSupported = $state(false);
	$effect(() => {
		desktopSupported = desktopNotifications.supported;
		desktop = desktopNotifications.enabled;
	});

	async function toggleDesktop(next: boolean) {
		if (next) {
			desktop = await desktopNotifications.enable();
			if (!desktop) toast.error(i18n.t('notifications.desktopDenied'));
		} else {
			desktopNotifications.disable();
			desktop = false;
		}
	}
</script>

<form method="POST" {@attach enhance} class="prefs">
	{#each groups as group (group.title)}
		<section class="card">
			<div class="card__hd">
				<h3 class="card__title">{group.title}</h3>
			</div>
			<div class="prefs__list">
				{#each group.fields as field (field)}
					<Form.Field form={prefsForm} name={field}>
						<Form.Control>
							{#snippet children({ props })}
								<div class="prefs__row">
									<div>
										<Form.Label>{i18n.t(`notifications.pref.${field}`)}</Form.Label>
										<Form.Description>{i18n.t(`notifications.pref.${field}Hint`)}</Form.Description>
									</div>
									<Switch {...props} bind:checked={$form[field]} />
								</div>
							{/snippet}
						</Form.Control>
					</Form.Field>
					{#if field === 'reminderTimer' && $form.reminderTimer}
						<Form.Field form={prefsForm} name="timerHours" class="prefs__sub">
							<Select.Root
								type="single"
								value={String($form.timerHours)}
								onValueChange={(v) => ($form.timerHours = Number(v))}
								items={hourItems}
							>
								<Form.Control>
									{#snippet children({ props })}
										<Form.Label>{i18n.t('notifications.timerHours')}</Form.Label>
										<Select.Trigger {...props} class="w-32">
											{i18n.t('notifications.hoursValue', { n: $form.timerHours })}
										</Select.Trigger>
									{/snippet}
								</Form.Control>
								<Select.Content>
									{#each hourItems as item (item.value)}
										<Select.Item
											value={item.value}
											label={i18n.t('notifications.hoursValue', { n: item.label })}
										/>
									{/each}
								</Select.Content>
							</Select.Root>
						</Form.Field>
					{/if}
				{/each}
			</div>
		</section>
	{/each}

	<section class="card">
		<div class="card__hd">
			<h3 class="card__title">{i18n.t('notifications.group.device')}</h3>
		</div>
		<div class="prefs__list">
			<div class="prefs__row">
				<div>
					<label for="desktop-notify" class="prefs__label">{i18n.t('notifications.desktop')}</label>
					<p class="prefs__hint">
						{desktopSupported
							? i18n.t('notifications.desktopHint')
							: i18n.t('notifications.desktopUnsupported')}
					</p>
				</div>
				<Switch
					id="desktop-notify"
					checked={desktop}
					disabled={!desktopSupported}
					onCheckedChange={toggleDesktop}
				/>
			</div>
		</div>
	</section>

	<div>
		<Button type="submit" disabled={$submitting}>{i18n.t('common.save')}</Button>
	</div>
</form>

<style>
	.prefs {
		display: flex;
		flex-direction: column;
		gap: var(--s-5);
		max-width: 720px;
	}
	.prefs__list {
		display: flex;
		flex-direction: column;
		gap: var(--s-4);
		padding: var(--s-4) var(--s-5) var(--s-5);
	}
	.prefs__row {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--s-4);
	}
	.prefs :global(.prefs__sub) {
		padding-left: var(--s-4);
		border-left: 2px solid var(--line);
	}
	.prefs__label {
		font-size: 13px;
		font-weight: 600;
		color: var(--ink);
	}
	.prefs__hint {
		font-size: 12px;
		color: var(--slate);
		margin: 2px 0 0;
	}
</style>
