import { refreshAll as refreshPage } from '$app/navigation';

let generation = $state(0);

/**
 * Promise for `await` in a `<svelte:boundary>`, created inside `$derived`: loads again after
 * `refreshAll()` or when a value read inside `load` changes.
 */
export function browserQuery<T>(load: () => Promise<T>): Promise<T> {
	void generation;
	return load();
}

/**
 * What `load` answered last, for a component that shows it: it stays while the
 * next answer is on its way. Loads again after `refreshAll()` or when a value
 * read inside `load` changes. Call it while the component is set up.
 */
export function latest<T>(load: () => Promise<T>) {
	let value = $state.raw<T>();
	let error = $state.raw<unknown>(null);
	$effect(() => {
		let wanted = true;
		browserQuery(load).then(
			(answer) => {
				if (!wanted) return;
				value = answer;
				error = null;
			},
			(err) => {
				if (wanted) error = err;
			}
		);
		return () => {
			wanted = false;
		};
	});
	return {
		/** `undefined` until the first answer. */
		get value() {
			return value;
		},
		/** Why the last call failed; `value` is still the answer before it. */
		get error() {
			return error;
		}
	};
}

/** What the frame keeps between pages is loaded again (lib/frame.ts). */
const caches: (() => void)[] = [];
export function onRefresh(clear: () => void): void {
	caches.push(clear);
}

/** Drops what is kept between pages; the next page asks anew. */
export function forget(): void {
	for (const clear of caches) clear();
}

/**
 * After a change: the frame, the page's `load` and every `browserQuery` load
 * again. The one way to do that; `refreshAll` of `$app/navigation` alone would
 * leave the frame as it was.
 */
export async function refreshAll(): Promise<void> {
	forget();
	generation++;
	await refreshPage();
}
