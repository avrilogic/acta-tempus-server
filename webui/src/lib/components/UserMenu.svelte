<!-- The account block at the bottom of the sidebar: who is signed in, which
	organisation is active, switching organisations, the account pages and
	signing out (docu/feat/collaboration O3, S2). -->
<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import {
		Bug01Icon,
		Building03Icon,
		Logout01Icon,
		Notification03Icon,
		SparklesIcon,
		UnfoldMoreIcon,
		UserAdd01Icon,
		UserCircleIcon
	} from '@hugeicons/core-free-icons';
	import LegalLinks from '#lib/components/auth/LegalLinks.svelte';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import { i18n } from '#lib/i18n/index.js';
	import { switchOrganization } from '#lib/org-switch.js';
	import { leave } from '#lib/sign-out.js';
	import type { CurrentUser } from '#lib/types.js';

	type MembershipRow = {
		orgId: string;
		name: string;
		kind: string;
		role: string;
		primaryColor: string;
	};

	let {
		user,
		memberships,
		onNavigate,
		onReport
	}: {
		user: CurrentUser;
		memberships: MembershipRow[];
		onNavigate?: () => void;
		/** "Fehler melden" (specs/014 US5); the entry is there only while the platform switch is on. */
		onReport?: () => void;
	} = $props();

	/** The provider of an organisation opened the session: the others are not in reach. */
	const onlyThisOrg = $derived(page.data.me?.onlyThisOrg ?? false);
	const active = $derived(memberships.find((m) => m.orgId === user.orgId) ?? null);

	function orgLabel(m: MembershipRow) {
		return m.kind === 'personal' ? i18n.t('userMenu.personalWorkspace') : m.name;
	}

	function go(path: string) {
		onNavigate?.();
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- callers pass resolve()d paths
		goto(path);
	}

	async function choose(orgId: string) {
		if (orgId === user.orgId) return;
		onNavigate?.();
		await switchOrganization(orgId);
	}
</script>

<DropdownMenu.Root>
	<DropdownMenu.Trigger>
		{#snippet child({ props })}
			<button {...props} type="button" class="user-menu" data-testid="user-menu">
				<span class="avatar" style="background:{user.color}">{user.initials}</span>
				<span class="user-menu__who">
					<span class="user-menu__name">{user.firstName} {user.lastName}</span>
					<span class="user-menu__org" data-testid="active-org">
						{active ? orgLabel(active) : user.isSuperadmin ? i18n.t('role.superadmin') : '—'}
					</span>
				</span>
				<HugeiconsIcon icon={UnfoldMoreIcon} size={15} class="user-menu__chev" />
			</button>
		{/snippet}
	</DropdownMenu.Trigger>
	<DropdownMenu.Content side="top" align="start" class="w-64">
		<DropdownMenu.Label class="flex flex-col gap-0.5">
			<span class="text-sm font-semibold text-[var(--ink)]">{user.firstName} {user.lastName}</span>
			<span class="truncate text-xs font-normal text-[var(--slate)]">{user.email}</span>
		</DropdownMenu.Label>
		<DropdownMenu.Separator />
		{#if memberships.length > 0}
			<DropdownMenu.Group>
				<DropdownMenu.GroupHeading class="text-[11px] tracking-wide text-[var(--mute)] uppercase">
					{i18n.t('userMenu.organizations')}
				</DropdownMenu.GroupHeading>
				<DropdownMenu.RadioGroup value={user.orgId ?? ''}>
					{#each memberships as m (m.orgId)}
						<DropdownMenu.RadioItem
							value={m.orgId}
							onSelect={() => choose(m.orgId)}
							data-testid="switch-org"
						>
							<span class="org-dot" style="background:{m.primaryColor}"></span>
							<span class="flex min-w-0 flex-1 flex-col">
								<span class="truncate text-[13px] text-[var(--ink)]">{orgLabel(m)}</span>
								<span class="text-[11px] text-[var(--slate)]">{i18n.t(`role.${m.role}`)}</span>
							</span>
						</DropdownMenu.RadioItem>
					{/each}
				</DropdownMenu.RadioGroup>
			</DropdownMenu.Group>
		{/if}
		{#if !onlyThisOrg}
			<DropdownMenu.Item onSelect={() => go(resolve('/(app)/profile/organizations'))}>
				<HugeiconsIcon icon={UserAdd01Icon} size={15} />
				{i18n.t('userMenu.join')}
			</DropdownMenu.Item>
		{/if}
		<DropdownMenu.Separator />
		<DropdownMenu.Item onSelect={() => go(resolve('/(app)/profile'))}>
			<HugeiconsIcon icon={UserCircleIcon} size={15} />
			{i18n.t('userMenu.profile')}
		</DropdownMenu.Item>
		<DropdownMenu.Item onSelect={() => go(resolve('/(app)/profile/notifications'))}>
			<HugeiconsIcon icon={Notification03Icon} size={15} />
			{i18n.t('userMenu.notifications')}
		</DropdownMenu.Item>
		{#if !onlyThisOrg}
			<DropdownMenu.Item onSelect={() => go(resolve('/(app)/profile/organizations'))}>
				<HugeiconsIcon icon={Building03Icon} size={15} />
				{i18n.t('userMenu.manageOrganizations')}
			</DropdownMenu.Item>
		{/if}
		<DropdownMenu.Item
			onSelect={() => go(resolve('/(app)/changelog'))}
			data-testid="user-menu-changelog"
		>
			<HugeiconsIcon icon={SparklesIcon} size={15} />
			{i18n.t('changelog.menu')}
			<span class="user-menu__version">{__APP_VERSION__.split('+')[0]}</span>
		</DropdownMenu.Item>
		{#if onReport}
			<DropdownMenu.Item
				onSelect={() => {
					onNavigate?.();
					onReport();
				}}
				data-testid="user-menu-report"
			>
				<HugeiconsIcon icon={Bug01Icon} size={15} />
				{i18n.t('report.menu')}
			</DropdownMenu.Item>
		{/if}
		<DropdownMenu.Separator />
		<DropdownMenu.Item variant="destructive" onSelect={leave}>
			<HugeiconsIcon icon={Logout01Icon} size={15} />
			{i18n.t('common.logout')}
		</DropdownMenu.Item>
		<svelte:boundary>
			<div class="user-menu__legal"><LegalLinks /></div>
			{#snippet pending()}{/snippet}
			{#snippet failed()}{/snippet}
		</svelte:boundary>
	</DropdownMenu.Content>
</DropdownMenu.Root>

<style>
	.user-menu__legal {
		padding: 4px 8px;
		color: var(--slate);
	}
	.user-menu__legal:empty {
		display: none;
	}
	.user-menu__version {
		margin-left: auto;
		font-size: 11px;
		color: var(--slate);
		font-variant-numeric: tabular-nums;
	}
	.user-menu {
		display: flex;
		align-items: center;
		gap: 10px;
		width: 100%;
		padding: 8px;
		border: none;
		background: none;
		border-radius: var(--r-3, 8px);
		cursor: pointer;
		text-align: left;
		color: inherit;
	}
	.user-menu:hover,
	.user-menu[data-state='open'] {
		background: rgba(255, 255, 255, 0.08);
	}
	.user-menu__who {
		flex: 1;
		min-width: 0;
		display: flex;
		flex-direction: column;
	}
	.user-menu__name {
		font-weight: 600;
		font-size: 13px;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.user-menu__org {
		font-size: 11px;
		color: rgba(255, 255, 255, 0.55);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.user-menu :global(.user-menu__chev) {
		flex-shrink: 0;
		color: rgba(255, 255, 255, 0.55);
	}
	.org-dot {
		width: 8px;
		height: 8px;
		border-radius: 50%;
		flex-shrink: 0;
	}
</style>
