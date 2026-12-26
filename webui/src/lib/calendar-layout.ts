/**
 * Placement of entries in a day column of the week calendar (specs/009 US2):
 * overlapping entries sit side by side, none hidden. Pure, so it can be
 * reasoned about without a browser.
 */

export type Placed = { col: number; cols: number };

/**
 * Assigns each interval a column; intervals that overlap (directly or through
 * a chain) share a cluster and all get its column count.
 */
export function placeOverlapping(
	items: { id: string; start: number; end: number }[]
): Map<string, Placed> {
	const sorted = [...items].sort((a, b) => a.start - b.start || b.end - a.end);
	const result = new Map<string, Placed>();

	let cluster: { id: string; col: number }[] = [];
	let colEnds: number[] = [];
	let clusterEnd = -Infinity;

	const flush = () => {
		for (const c of cluster) result.set(c.id, { col: c.col, cols: colEnds.length });
		cluster = [];
		colEnds = [];
	};

	for (const item of sorted) {
		if (item.start >= clusterEnd) {
			flush();
			clusterEnd = -Infinity;
		}
		let col = colEnds.findIndex((end) => end <= item.start);
		if (col === -1) {
			col = colEnds.length;
			colEnds.push(item.end);
		} else {
			colEnds[col] = item.end;
		}
		cluster.push({ id: item.id, col });
		clusterEnd = Math.max(clusterEnd, item.end);
	}
	flush();
	return result;
}

/** Rounds minutes to the nearest step (15 in the calendar). */
export function snapMinutes(minutes: number, step = 15): number {
	return Math.round(minutes / step) * step;
}

/**
 * Zoom of the week's time axis: 1 is 44 px per hour. Ctrl + wheel and pinch
 * zoom smoothly between the bounds, the buttons step through the levels.
 */
export const ZOOM_LEVELS = [0.75, 1, 1.5, 2, 3, 4, 6, 8] as const;
const ZOOM_MIN = ZOOM_LEVELS[0];
const ZOOM_MAX = ZOOM_LEVELS[ZOOM_LEVELS.length - 1];

export function clampZoom(zoom: number): number {
	return Number.isFinite(zoom) ? Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, zoom)) : 1;
}

/** The next level up (`1`) or down (`-1`) from any zoom, also one between levels. */
export function stepZoom(zoom: number, dir: 1 | -1): number {
	const z = clampZoom(zoom);
	const next =
		dir > 0
			? ZOOM_LEVELS.find((l) => l > z + 1e-3)
			: [...ZOOM_LEVELS].reverse().find((l) => l < z - 1e-3);
	return next ?? z;
}
