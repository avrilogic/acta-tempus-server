/**
 * CHANGELOG.md (English) or CHANGELOG.de.md read into versions for the "Was
 * ist neu" page (pure; no
 * imports). The file follows a small part of Markdown: `## [version] – date`,
 * `### Section`, list items `- text` with indented continuation lines, and
 * inside a text `**strong**` and `` `code` ``. Anything else under a version is
 * kept as a plain paragraph. Nothing here produces HTML: the page renders the
 * spans as text (docu/release.md).
 */

export type ChangelogSpan = { text: string; strong?: boolean; code?: boolean };

export type ChangelogSection = {
	/** Empty for text before the first `###` of a version. */
	title: string;
	items: ChangelogSpan[][];
};

export type ChangelogVersion = {
	version: string;
	/** `YYYY-MM-DD`, or null when the heading has none. */
	date: string | null;
	sections: ChangelogSection[];
};

const VERSION_HEADING = /^##\s+\[([^\]]+)\](?:\s*[–—-]\s*(\d{4}-\d{2}-\d{2}))?\s*$/;
const SECTION_HEADING = /^###\s+(.+?)\s*$/;
const LIST_ITEM = /^[-*]\s+(.*)$/;

/** Headings of the not yet released part; the page leaves it out. */
const UNRELEASED = new Set(['unveröffentlicht', 'unreleased']);

/** Splits a text into plain, strong and code spans. */
export function changelogSpans(text: string): ChangelogSpan[] {
	const spans: ChangelogSpan[] = [];
	for (const part of text.split(/(\*\*[^*]+\*\*|`[^`]+`)/)) {
		if (!part) continue;
		if (part.startsWith('**') && part.endsWith('**') && part.length > 4) {
			spans.push({ text: part.slice(2, -2), strong: true });
		} else if (part.startsWith('`') && part.endsWith('`') && part.length > 2) {
			spans.push({ text: part.slice(1, -1), code: true });
		} else {
			spans.push({ text: part });
		}
	}
	return spans;
}

/** The released versions of a changelog, newest first as written in the file. */
export function parseChangelog(markdown: string): ChangelogVersion[] {
	const versions: ChangelogVersion[] = [];
	let version: ChangelogVersion | null = null;
	let section: ChangelogSection | null = null;
	let item: string | null = null;

	const flush = () => {
		if (item === null || !version) {
			item = null;
			return;
		}
		if (!section) {
			section = { title: '', items: [] };
			version.sections.push(section);
		}
		section.items.push(changelogSpans(item.trim()));
		item = null;
	};

	for (const line of markdown.split(/\r?\n/)) {
		const heading = VERSION_HEADING.exec(line);
		if (heading) {
			flush();
			version = { version: heading[1].trim(), date: heading[2] ?? null, sections: [] };
			section = null;
			versions.push(version);
			continue;
		}
		if (!version) continue; // title and introduction of the file
		const sectionHeading = SECTION_HEADING.exec(line);
		if (sectionHeading) {
			flush();
			section = { title: sectionHeading[1], items: [] };
			version.sections.push(section);
			continue;
		}
		if (!line.trim()) {
			flush();
			continue;
		}
		const listItem = LIST_ITEM.exec(line);
		if (listItem) {
			flush();
			item = listItem[1];
		} else if (item !== null) {
			item += ' ' + line.trim();
		} else {
			item = line.trim();
		}
	}
	flush();

	return versions
		.filter((v) => !UNRELEASED.has(v.version.toLowerCase()))
		.map((v) => ({ ...v, sections: v.sections.filter((s) => s.items.length > 0) }));
}

/** `0.2.0+2e3721d` → `0.2.0`: the release a build belongs to. */
export function releaseOf(appVersion: string): string {
	return appVersion.split('+')[0];
}
