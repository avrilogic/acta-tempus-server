import type { HandleClientError } from '@sveltejs/kit/hooks';
import { Code, ConnectError } from '@connectrpc/connect';
import { errorText } from '#lib/api.js';
import { i18n } from '#lib/i18n/index.js';

const STATUS: Partial<Record<Code, number>> = {
	[Code.InvalidArgument]: 400,
	[Code.PermissionDenied]: 403,
	[Code.NotFound]: 404,
	[Code.Aborted]: 409,
	[Code.AlreadyExists]: 409,
	[Code.FailedPrecondition]: 409,
	[Code.Unavailable]: 503
};

/** What +error.svelte shows when a page cannot load: the server's sentence. */
export const handleError: HandleClientError = ({ kind, error }) => {
	if (kind === 'framework') return { message: i18n.t('errors.notFound') };
	if (error instanceof ConnectError)
		return { status: STATUS[error.code] ?? 500, message: errorText(error) };
	if (kind === 'unknown') {
		console.error(error);
		return { message: i18n.t('errors.generic') };
	}
};
