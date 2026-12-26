<script lang="ts">
	import { toast } from 'svelte-sonner';
	import { TimeInput } from '#lib/components/datetime/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import { errorText } from '#lib/api.js';
	import { attendance } from '#lib/attendance.svelte.js';
	import { resolveRecord, type Resolution } from '#lib/calls/attendance.js';
	import { refreshAll } from '#lib/refresh.svelte.js';
	import { i18n } from '#lib/i18n/index.js';

	/**
	 * Yesterday's session that was never clocked out: set its end, count it as a
	 * business trip, or ignore it. Mounted with the header clock in both modes,
	 * so a record from before a switch to the entries mode is still resolved
	 * (moved out of the former sidebar widget, specs/012 R7).
	 */

	const id = $derived(attendance.unresolvedPrev?.id);
	const clockedIn = $derived(attendance.unresolvedPrev?.clockedIn ?? 0);
	/** Closed without an answer; asked again with the next page load. */
	let closed = $state<string>();

	function proposedEnd() {
		const d = new Date(Math.min(clockedIn + 10 * 3600_000, Date.now()));
		return [d.getHours(), d.getMinutes()].map((n) => String(n).padStart(2, '0')).join(':');
	}

	let action = $state<Resolution['action']>('correct');
	let time = $derived(proposedEnd());
	let busy = $state(false);

	/** The end at the typed time, on the next day when it is before the start. */
	function endAt(hhmm: string): number {
		const [h, m] = hhmm.split(':').map(Number);
		const end = new Date(clockedIn);
		end.setHours(h, m, 0, 0);
		if (end.getTime() <= clockedIn) end.setDate(end.getDate() + 1);
		return end.getTime();
	}

	async function apply() {
		if (!id) return;
		busy = true;
		try {
			await resolveRecord(
				id,
				action === 'correct' ? { action, clockedOut: endAt(time) } : { action }
			);
			await refreshAll();
		} catch (err) {
			toast.error(errorText(err));
		} finally {
			busy = false;
		}
	}
</script>

{#if id && id !== closed}
	<div
		style="position:fixed;inset:0;background:rgba(0,0,0,0.4);z-index:500;display:flex;align-items:center;justify-content:center;padding:16px"
		onmousedown={(e) => e.target === e.currentTarget && (closed = id)}
		onkeydown={(e) => e.key === 'Escape' && (closed = id)}
		role="dialog"
		aria-modal="true"
		tabindex="-1"
	>
		<div
			style="background:var(--white);border-radius:var(--r-3);padding:24px;width:min(420px,100%);box-shadow:0 8px 40px rgba(0,0,0,0.16)"
		>
			<div style="display:flex;align-items:flex-start;gap:12px;margin-bottom:16px">
				<div
					style="width:32px;height:32px;border-radius:50%;background:#fef3c7;display:flex;align-items:center;justify-content:center;flex-shrink:0"
				>
					<svg
						width="16"
						height="16"
						viewBox="0 0 24 24"
						fill="none"
						stroke="#d97706"
						stroke-width="2"
					>
						<path
							d="M10.29 3.86L1.82 18a2 2 0 0 0 1.71 3h16.94a2 2 0 0 0 1.71-3L13.71 3.86a2 2 0 0 0-3.42 0z"
						/><line x1="12" y1="9" x2="12" y2="13" /><line x1="12" y1="17" x2="12.01" y2="17" />
					</svg>
				</div>
				<div>
					<div style="font-weight:700;font-size:14px;color:var(--ink);margin-bottom:3px">
						{i18n.t('attendance.unresolved.title')}
					</div>
					<div style="font-size:12px;color:var(--slate)">
						{i18n.t('attendance.unresolved.body')}
					</div>
				</div>
			</div>

			<div
				style="display:flex;gap:4px;margin-bottom:16px;background:var(--paper);border-radius:var(--r-2);padding:3px"
			>
				{#each [['correct', i18n.t('attendance.unresolved.setTime')], ['business_trip', i18n.t('attendance.businessTrip')], ['ignore', i18n.t('attendance.unresolved.ignore')]] as [val, label] (val)}
					<button
						onclick={() => (action = val as typeof action)}
						style="flex:1;height:28px;border:none;border-radius:calc(var(--r-2) - 2px);font-size:11px;font-weight:600;cursor:pointer;transition:all 100ms;background:{action ===
						val
							? 'var(--white)'
							: 'transparent'};color:{action === val
							? 'var(--ink)'
							: 'var(--slate)'};box-shadow:{action === val ? '0 1px 3px rgba(0,0,0,0.1)' : 'none'}"
					>
						{label}
					</button>
				{/each}
			</div>

			{#if action === 'correct'}
				<div class="field" style="margin-bottom:16px">
					<Label for="resolve-time">{i18n.t('attendance.unresolved.endTime')}</Label>
					<TimeInput id="resolve-time" bind:value={time} inputClass="font-mono" />
				</div>
			{:else if action === 'business_trip'}
				<div
					style="background:var(--paper);border-radius:var(--r-2);padding:12px;margin-bottom:16px;font-size:12px;color:var(--slate)"
				>
					Die gesamte Session wird als Dienstreise gewertet und jetzt ausgestempelt.
				</div>
			{:else}
				<div
					style="background:#fff7ed;border-radius:var(--r-2);padding:12px;margin-bottom:16px;font-size:12px;color:#92400e"
				>
					Die Session wird als ungelöst markiert und in der Auswertung nicht berücksichtigt.
				</div>
			{/if}

			<div style="display:flex;justify-content:flex-end;gap:8px">
				<button
					onclick={() => (closed = id)}
					style="height:34px;padding:0 14px;border:1px solid var(--line);border-radius:var(--r-2);background:var(--white);color:var(--slate);font-size:13px;cursor:pointer"
				>
					{i18n.t('common.close')}
				</button>
				<button
					onclick={apply}
					disabled={busy || (action === 'correct' && !time)}
					style="height:34px;padding:0 16px;border:none;border-radius:var(--r-2);background:var(--wine);color:#fff;font-size:13px;font-weight:600;cursor:pointer;opacity:{busy
						? 0.6
						: 1}"
				>
					{busy ? i18n.t('common.saving') : i18n.t('attendance.unresolved.apply')}
				</button>
			</div>
		</div>
	</div>
{/if}
