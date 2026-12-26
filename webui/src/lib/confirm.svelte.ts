/**
 * Promise-based confirmation, the replacement for the browser's `confirm()`:
 *
 *   if (!(await confirmDialog({ title: i18n.t('…') }))) return;
 *
 * Rendered by <ConfirmHost /> in the root layout as a shadcn AlertDialog.
 */
export type ConfirmOptions = {
	title: string;
	description?: string;
	confirmLabel?: string;
	destructive?: boolean;
};

type Request = ConfirmOptions & { resolve: (ok: boolean) => void };

let request = $state<Request | null>(null);

export const confirmState = {
	get current() {
		return request;
	}
};

export function confirmDialog(options: ConfirmOptions): Promise<boolean> {
	// A second request replaces the first, which counts as cancelled.
	request?.resolve(false);
	return new Promise((resolve) => {
		request = { ...options, resolve };
	});
}

/** Called by ConfirmHost when the user decides. */
export function settleConfirm(ok: boolean) {
	request?.resolve(ok);
	request = null;
}
