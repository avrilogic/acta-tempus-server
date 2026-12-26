import { toast } from 'svelte-sonner';
import { i18n } from '#lib/i18n/index.js';

/** Copies `text` and says so. Without a clipboard (insecure context), `source`,
 *  the element that shows it, is selected for Ctrl+C instead. */
export async function copyText(text: string, source: HTMLElement | null | undefined) {
	try {
		await navigator.clipboard.writeText(text);
		toast.success(i18n.t('apiKeys.created.copied'));
	} catch {
		if (source instanceof HTMLInputElement) source.select();
		else if (source) getSelection()?.selectAllChildren(source);
		toast.info(i18n.t('apiKeys.created.selected'));
	}
}
