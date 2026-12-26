import { error } from '@sveltejs/kit';
import { i18n } from '#lib/i18n/index.js';

/** An unknown address keeps the frame of the app around the message. */
export const load = () => error(404, i18n.t('errors.notFound'));
