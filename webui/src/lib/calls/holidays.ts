import { holidays } from '#lib/api.js';
import {
	SyncStatus,
	type HolidayRegion as PbRegion,
	type HolidaySyncConfig as PbSyncConfig,
	type ImportedHoliday as PbHoliday
} from '#lib/gen/acta/leave/v1/holidays_pb.js';
import type { HolidayRegion, HolidaySyncConfig, ImportedHoliday } from '#lib/types.js';
import { msOrNull, word } from './wire.js';

const toRegion = (r: PbRegion): HolidayRegion => ({
	id: r.id,
	countryCode: r.countryCode,
	countryName: r.countryName,
	subdivisionCode: r.subdivisionCode ?? null,
	subdivisionName: r.subdivisionName ?? null,
	lastSyncedAt: msOrNull(r.lastSyncedAt)
});

const toHoliday = (h: PbHoliday): ImportedHoliday => ({
	id: h.id,
	regionId: h.regionId,
	date: h.date,
	name: h.name,
	isOverridden: h.isOverridden
});

const toSyncConfig = (c: PbSyncConfig): HolidaySyncConfig => ({
	cronSchedule: c.cronSchedule,
	isActive: c.isActive,
	yearsAhead: c.yearsAhead,
	lastRunAt: msOrNull(c.lastRunAt),
	lastRunStatus: word(SyncStatus, c.lastRunStatus),
	lastRunMessage: c.lastRunMessage ?? null
});

export interface HolidayRegions {
	allRegions: HolidayRegion[];
	subscribedRegionIds: string[];
	/** Of the subscribed regions, by day. */
	importedHolidays: ImportedHoliday[];
}

/** The regions the active organisation can subscribe to and what they bring. */
export async function loadHolidayRegions(): Promise<HolidayRegions> {
	const res = await holidays.regions({});
	return {
		allRegions: res.allRegions.map(toRegion),
		subscribedRegionIds: res.subscribedRegionIds,
		importedHolidays: res.importedHolidays.map(toHoliday)
	};
}

export async function subscribeRegion(regionId: string, subscribed: boolean): Promise<void> {
	await holidays.setSubscription({ regionId, subscribed });
}

/** Every region and the schedule of the import (platform administrators, like all below). */
export async function loadHolidayImport(): Promise<{
	regions: HolidayRegion[];
	syncConfig: HolidaySyncConfig;
}> {
	const res = await holidays.overview({});
	return { regions: res.regions.map(toRegion), syncConfig: toSyncConfig(res.syncConfig!) };
}

export async function previewHolidays(regionId: string, year: number): Promise<ImportedHoliday[]> {
	return (await holidays.preview({ regionId, year })).holidays.map(toHoliday);
}

export async function updateSyncConfig(
	set: Pick<HolidaySyncConfig, 'cronSchedule' | 'isActive' | 'yearsAhead'>
): Promise<void> {
	await holidays.updateConfig(set);
}

/** A failed import is an answer too. */
export interface ImportResult {
	success: boolean;
	message: string;
}

/** Imports the holidays of all regions now; it takes minutes. */
export async function syncHolidays(): Promise<ImportResult> {
	const { success, message } = await holidays.sync({});
	return { success, message };
}

/** Imports the countries and their parts. */
export async function importRegions(): Promise<ImportResult> {
	const { success, message } = await holidays.refreshRegions({});
	return { success, message };
}
