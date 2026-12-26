import { toast } from 'svelte-sonner';
import { confirmDialog } from '#lib/confirm.svelte.js';
import { i18n } from '#lib/i18n/index.js';
import { errorMessage } from '#lib/api.js';
import { revertAgentDay as revertDay } from '#lib/calls/entries.js';
import { refreshAll } from '#lib/refresh.svelte.js';

/**
 * "Agent-Änderungen dieses Tages rückgängig" (specs/013 US5): takes back the
 * agent's operations that touched the day, after asking; the toast says how
 * many and which entries stayed because someone changed them since.
 */
export async function revertAgentDay(day: string): Promise<void> {
	const [y, m, d] = day.split('-').map(Number);
	const ok = await confirmDialog({
		title: i18n.t('agent.revertDay.confirm', { date: i18n.formatDate(new Date(y, m - 1, d)) }),
		description: i18n.t('agent.revertDay.confirmBody'),
		confirmLabel: i18n.t('agent.revertDay.confirmAction'),
		destructive: true
	});
	if (!ok) return;
	try {
		const { operations, skippedEntries } = await revertDay(day);
		await refreshAll();
		const skipped = skippedEntries.length;
		if (operations === 0 && skipped === 0) {
			toast.info(i18n.t('agent.revertDay.none'));
			return;
		}
		const message = i18n.t('agent.revertDay.done', { count: operations });
		if (skipped > 0) {
			toast.warning(message, {
				description: i18n.t('agent.revertDay.skipped', { count: skipped })
			});
		} else toast.success(message);
	} catch (err) {
		toast.error(errorMessage(err, i18n.t('agent.revertDay.failed')));
	}
}
