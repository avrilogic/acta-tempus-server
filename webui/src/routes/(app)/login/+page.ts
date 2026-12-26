import { signUpStatus } from '#lib/calls/sign-up.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async () => ({ status: await signUpStatus() });
