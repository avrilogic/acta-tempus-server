import { writable, derived } from 'svelte/store';
import { can as canAbility, type Ability } from '#lib/permissions.js';
import type { CurrentUser } from '#lib/types.js';

export const currentUser = writable<CurrentUser | null>(null);

export const can = derived(
	currentUser,
	($user) => (ability: Ability) => ($user ? canAbility($user, ability) : false)
);
