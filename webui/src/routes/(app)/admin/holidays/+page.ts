import { loadHolidayImport } from '#lib/calls/holidays.js';
import type { PageLoad } from './$types';

export const load: PageLoad = () => loadHolidayImport();
