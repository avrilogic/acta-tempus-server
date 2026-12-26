import { loadDocuments } from '#lib/calls/files.js';
import type { PageLoad } from './$types';

export const load: PageLoad = () => loadDocuments();
