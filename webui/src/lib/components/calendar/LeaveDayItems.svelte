<script lang="ts">
	import * as ContextMenu from '#lib/components/ui/context-menu/index.js';
	import { i18n } from '#lib/i18n/index.js';
	import {
		editLeave,
		recordHalfDay,
		recordLeave,
		reportSick,
		setLeaveHalfDay,
		withdrawLeave
	} from '#lib/leave-actions.js';
	import type { LeaveRow } from '#lib/leave/requests.js';

	/**
	 * The leave part of a day's menu (specs/010 US3 scenario 5), the same in
	 * the month, the week's all-day row and the year: record (also for a
	 * selected range), half a day, edit, withdraw, report sick.
	 */
	let {
		day,
		leave,
		canRecord,
		canSick,
		selection = null,
		separator = true
	}: {
		day: string;
		/** The leave covering the day, if any. */
		leave: LeaveRow | null;
		/** A working day without absence, holiday or closure taking all of it. */
		canRecord: boolean;
		/** A working day without sickness or another absence. */
		canSick: boolean;
		/** The selected range when the day lies in it. */
		selection?: { from: string; to: string } | null;
		separator?: boolean;
	} = $props();

	const halfHere = $derived(
		!!leave && ((leave.halfStart && day === leave.from) || (leave.halfEnd && day === leave.to))
	);
	const any = $derived(!!selection || !!leave || canRecord || canSick);
</script>

{#if any && separator}
	<ContextMenu.Separator />
{/if}
{#if selection && selection.from !== selection.to}
	<ContextMenu.Item
		data-testid="day-leave-selection"
		onSelect={() => recordLeave(selection.from, selection.to)}
	>
		{i18n.t('leave.menu.recordSelection')}
	</ContextMenu.Item>
{/if}
{#if leave}
	<ContextMenu.Item data-testid="day-leave-edit" onSelect={() => editLeave(leave)}>
		{leave.status === 'requested' ? i18n.t('leave.menu.editRequest') : i18n.t('leave.menu.edit')}
	</ContextMenu.Item>
	<ContextMenu.Item
		data-testid={halfHere ? 'day-leave-full' : 'day-leave-half'}
		onSelect={() => setLeaveHalfDay(leave, day, !halfHere)}
	>
		{halfHere ? i18n.t('leave.menu.fullDay') : i18n.t('leave.menu.halfDay')}
	</ContextMenu.Item>
	<ContextMenu.Item data-testid="day-leave-withdraw" onSelect={() => withdrawLeave(leave)}>
		{leave.status === 'requested'
			? i18n.t('leave.menu.withdrawRequest')
			: i18n.t('leave.menu.withdraw')}
	</ContextMenu.Item>
{:else if canRecord}
	<ContextMenu.Item data-testid="day-leave-record" onSelect={() => recordLeave(day)}>
		{i18n.t('leave.menu.record')}
	</ContextMenu.Item>
	<ContextMenu.Item data-testid="day-leave-half-new" onSelect={() => recordHalfDay(day)}>
		{i18n.t('leave.menu.halfDay')}
	</ContextMenu.Item>
{/if}
{#if canSick}
	<ContextMenu.Item data-testid="day-sick" onSelect={() => reportSick(day, !!leave)}>
		{i18n.t('leave.menu.sick')}
	</ContextMenu.Item>
{/if}
