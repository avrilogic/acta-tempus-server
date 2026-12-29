<script lang="ts">
	import { untrack } from 'svelte';
	import { toast } from 'svelte-sonner';
	import { saveNotificationPrefs } from '#lib/calls/notifications.js';
	import { createForm } from '#lib/form.js';
	import * as Form from '#lib/components/ui/form/index.js';
	import * as Select from '#lib/components/ui/select/index.js';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import * as ToggleGroup from '#lib/components/ui/toggle-group/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import MailAddress from '#lib/components/MailAddress.svelte';
	import { NotificationPrefsSchema } from '#lib/schemas/notifications.js';
	import type { MailPreset, MailWay, NewsKind } from '#lib/notifications.js';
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

	/** Always in the list: there is a mail to choose for, but no switch. */
	type Listed = 'invites' | 'reports';
	const isListed = (kind: NewsKind): kind is Listed => kind === 'invites' || kind === 'reports';
	const groups: { title: string; kinds: NewsKind[] }[] = $derived.by(() => {
		void i18n.locale;
		// Without mail there is nothing to choose for them.
		const listed = (kind: Listed): NewsKind[] => (mail ? [kind] : []);
		return [
			{
				title: i18n.t('notifications.group.work'),
				kinds: [...listed('invites'), 'team', 'leave', 'entries', 'budget', ...listed('reports')]
			},
			{
				title: i18n.t('notifications.group.reminders'),
				kinds: ['reminderTimer', 'reminderAttendance', 'reminderMissingTime']
			}
		];
	});

	const mail = $derived(data.mail);
	let confirmed = $state(untrack(() => data.mail?.confirmed ?? false));
	const presets: MailPreset[] = ['quiet', 'all', 'own'];
	const ways: MailWay[] = ['atOnce', 'daily', 'never'];

	/** When its mail comes with what is chosen above. */
	function wayOf(kind: NewsKind): MailWay {
		if ($form.mailPreset === 'all') return 'atOnce';
		return $form.mailPreset === 'own' ? $form[`${kind}Mail`] : mail!.quiet[kind];
	}
	/** One of its own begins with what was shown. */
	function choosePreset(preset: MailPreset) {
		if (preset === 'own' && $form.mailPreset !== 'own')
			for (const kind of Object.keys(mail!.quiet) as NewsKind[]) $form[`${kind}Mail`] = wayOf(kind);
		$form.mailPreset = preset;
	}
	function chooseWay(kind: NewsKind, way: MailWay) {
		if (way === wayOf(kind)) return;
		choosePreset('own');
		$form[`${kind}Mail`] = way;
	}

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

{#snippet mailOf(kind: NewsKind)}
	<Select.Root
		type="single"
		value={wayOf(kind)}
		onValueChange={(way) => chooseWay(kind, way as MailWay)}
		items={ways.map((way) => ({ value: way, label: i18n.t(`notifications.way.${way}`) }))}
	>
		<Select.Trigger
			class="prefs__way"
			aria-label="{i18n.t(`notifications.pref.${kind}`)}: {i18n.t('notifications.col.mail')}"
			data-testid="mail-{kind}"
		>
			{i18n.t(`notifications.way.${wayOf(kind)}`)}
		</Select.Trigger>
		<Select.Content>
			{#each ways as way (way)}
				<Select.Item value={way} label={i18n.t(`notifications.way.${way}`)} />
			{/each}
		</Select.Content>
	</Select.Root>
{/snippet}

<div class="prefs">
	{#if mail}
		<section class="card" data-testid="mail-prefs">
			<div class="card__hd">
				<h3 class="card__title">{i18n.t('notifications.mail.title')}</h3>
			</div>
			<div class="prefs__list">
				<MailAddress address={mail.address} bind:confirmed />
				<ToggleGroup.Root
					type="single"
					variant="outline"
					value={$form.mailPreset}
					onValueChange={(v) => v && choosePreset(v as MailPreset)}
					class="flex-wrap"
					aria-label={i18n.t('notifications.mail.title')}
				>
					{#each presets as preset (preset)}
						<ToggleGroup.Item value={preset}>
							{i18n.t(`notifications.mail.preset.${preset}`)}
						</ToggleGroup.Item>
					{/each}
				</ToggleGroup.Root>
				<p class="prefs__hint">
					{i18n.t(`notifications.mail.preset.${$form.mailPreset}Hint`)}
					{i18n.t('notifications.mail.always')}
				</p>
			</div>
		</section>
	{/if}

	<form method="POST" {@attach enhance} class="prefs">
		{#each groups as group (group.title)}
			<section class="card">
				<div class="card__hd">
					<h3 class="card__title">{group.title}</h3>
					{#if mail}
						<div class="prefs__cols" aria-hidden="true">
							<span>{i18n.t('notifications.col.list')}</span>
							<span>{i18n.t('notifications.col.mail')}</span>
						</div>
					{/if}
				</div>
				<div class="prefs__list">
					{#each group.kinds as field (field)}
						{#if isListed(field)}
							<div class="prefs__row prefs__row--mail">
								<div>
									<span class="prefs__label">{i18n.t(`notifications.pref.${field}`)}</span>
									<p class="prefs__hint">{i18n.t(`notifications.pref.${field}Hint`)}</p>
								</div>
								<span class="prefs__always">{i18n.t('notifications.always')}</span>
								{@render mailOf(field)}
							</div>
						{:else}
							<Form.Field form={prefsForm} name={field}>
								<Form.Control>
									{#snippet children({ props })}
										<div class={['prefs__row', { 'prefs__row--mail': mail }]}>
											<div>
												<Form.Label>{i18n.t(`notifications.pref.${field}`)}</Form.Label>
												<Form.Description>
													{i18n.t(`notifications.pref.${field}Hint`)}
												</Form.Description>
											</div>
											<Switch {...props} bind:checked={$form[field]} />
											{#if mail}{@render mailOf(field)}{/if}
										</div>
									{/snippet}
								</Form.Control>
							</Form.Field>
						{/if}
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
						<label for="desktop-notify" class="prefs__label">
							{i18n.t('notifications.desktop')}
						</label>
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
</div>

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
	/* What it is, the switch for the list, when its mail comes. */
	.prefs__row--mail {
		display: grid;
		grid-template-columns: 1fr 72px 150px;
	}
	.prefs__cols {
		display: grid;
		grid-template-columns: 72px 150px;
		gap: var(--s-4);
		margin-left: auto;
		/* As far in as the rows below. */
		padding-right: 20px;
		font-size: 12px;
		color: var(--slate);
	}
	.prefs :global(.prefs__way) {
		width: 100%;
	}
	.prefs__always {
		font-size: 12px;
		color: var(--slate);
	}
	/* Labels of the fields like those beside them. */
	.prefs__row :global([data-slot='form-label']) {
		font-size: 13px;
		font-weight: 600;
		letter-spacing: normal;
		text-transform: none;
		color: var(--ink);
	}
	.prefs__row :global([data-slot='form-description']) {
		font-size: 12px;
		line-height: 1.5;
	}
	@media (max-width: 640px) {
		.prefs__row--mail {
			grid-template-columns: 1fr 150px;
			gap: var(--s-2) var(--s-4);
		}
		.prefs__row--mail > :first-child {
			grid-column: 1 / -1;
		}
		.prefs__cols {
			display: none;
		}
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
