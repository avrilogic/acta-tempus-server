// The only place that sets up Superforms. This app is a pure SPA and its server
// speaks Connect, so there are no form actions: the schema is checked in the
// browser, then `submit` makes the call.
import { fromAction } from 'svelte/attachments';
import { get } from 'svelte/store';
import { toast } from 'svelte-sonner';
import { setError, superForm } from 'sveltekit-superforms';
import { valibotClient } from 'sveltekit-superforms/adapters/valibot';
import type { GenericSchema } from 'valibot';
import { errorText, fieldErrors } from './api.js';

type Values = Record<string, unknown>;

interface Options<T> {
	id?: string;
	/** Empty the form again after a success. */
	reset?: boolean;
	/** Where a refusal of the backend stands that names no field; a toast otherwise. */
	failed?: (keyof T & string) | ((message: string) => void);
	/** After a success. */
	done?: (values: T) => void;
	/** There is nothing to check or to send: on to `done`. */
	skip?: (values: T) => boolean;
}

/**
 * A form: `$form` holds the values, `$errors` what the schema and the backend
 * say about them, `$submitting` is true during the call. The <form> gets
 * `method="POST"` and `{@attach enhance}`, a field goes into <Form.Field>.
 *
 * `submit` gets the checked values. If it throws, the form keeps what was typed
 * and still counts as changed.
 */
export function createForm<T extends Values>(
	schema: GenericSchema<T, T>,
	initial: T,
	submit: (values: T) => Promise<unknown>,
	{ id, reset = false, failed = toast.error, done, skip }: Options<T> = {}
) {
	const form = superForm<T, never>(initial, {
		id,
		SPA: true,
		// One sentence per field: the first that is wrong.
		validators: valibotClient(schema, { config: { abortPipeEarly: true } }),
		resetForm: reset,
		clearOnSubmit: 'errors-and-message',
		// There are no load functions to run again and no action whose result a page shows.
		invalidateAll: false,
		applyAction: false,
		onSubmit({ cancel }) {
			const values = get(form.form);
			if (!skip?.(values)) return;
			cancel();
			done?.(values);
		},
		async onUpdate({ form, cancel }) {
			if (!form.valid) return;
			try {
				await submit(form.data);
			} catch (err) {
				const fields = Object.entries(fieldErrors(err)).filter(([name]) => name in form.data);
				if (fields.length === 0 && typeof failed === 'string')
					fields.push([failed, errorText(err)]);
				for (const [name, message] of fields) setError(form, name as never, message);
				if (fields.length > 0) return;
				cancel();
				if (typeof failed === 'function') failed(errorText(err));
				return;
			}
			done?.(form.data);
		}
	});
	return { ...form, enhance: fromAction(form.enhance) };
}
