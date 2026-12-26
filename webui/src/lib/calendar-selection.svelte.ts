/**
 * A range of days chosen over day cells (specs/010 FR-010): drag across days
 * with the mouse or a pen, or click a first day and Shift-click a last one.
 * Keys are `YYYY-MM-DD`, so the order of the strings is the order of days.
 * Touch keeps scrolling; there the day menu offers the dialog instead.
 */
export class DaySelection {
	from = $state<string | null>(null);
	to = $state<string | null>(null);
	/** Where a drag or a Shift-click range starts. */
	anchor = $state<string | null>(null);
	dragging = $state(false);
	/** Pointer pressed on a day, not dragged yet. */
	#pressed: string | null = null;
	/** A drag just ended: the click that follows it is not a click. */
	#swallowClick = false;

	get active() {
		return this.from !== null && this.to !== null;
	}

	has(key: string) {
		return this.active && this.from! <= key && key <= this.to!;
	}

	#set(a: string, b: string) {
		this.from = a <= b ? a : b;
		this.to = a <= b ? b : a;
	}

	clear() {
		this.from = null;
		this.to = null;
		this.anchor = null;
		this.dragging = false;
		this.#pressed = null;
	}

	/** pointerdown on a day: a drag may start from here. */
	press(key: string, event: PointerEvent) {
		// A drag that ended on another day clicks no day: forget it at the next press.
		this.#swallowClick = false;
		if (event.button !== 0 || event.pointerType === 'touch' || event.shiftKey) return;
		this.#pressed = key;
	}

	/** pointerenter on a day while pressed: the drag runs. */
	enter(key: string) {
		if (this.#pressed === null) return;
		if (!this.dragging && key !== this.#pressed) {
			this.dragging = true;
			this.anchor = this.#pressed;
		}
		if (this.dragging) this.#set(this.anchor!, key);
	}

	/** pointerup anywhere: a drag leaves its range selected. */
	release() {
		if (this.dragging) this.#swallowClick = true;
		this.dragging = false;
		this.#pressed = null;
	}

	/**
	 * The click on a day. Returns true when the selection used it (Shift-click,
	 * the end of a drag, or clearing a range); false lets the cell do its own
	 * thing (open the week).
	 */
	click(key: string, event: MouseEvent): boolean {
		if (this.#swallowClick) {
			this.#swallowClick = false;
			return true;
		}
		if (event.shiftKey) {
			if (this.anchor === null) this.anchor = key;
			this.#set(this.anchor, key);
			return true;
		}
		if (this.active) {
			this.clear();
			return true;
		}
		return false;
	}
}
