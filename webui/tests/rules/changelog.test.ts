import { readFileSync } from 'node:fs';
import { describe, expect, test } from 'vitest';
import { changelogSpans, parseChangelog, releaseOf } from '#lib/changelog.js';

/** The rules behind "Was ist neu", and what a release needs in both files (docu/release.md). */

const pkg = JSON.parse(readFileSync('package.json', 'utf8')) as { version: string };
const file = readFileSync('../CHANGELOG.md', 'utf8');
const chart = readFileSync('../deploy/helm/acta-tempus/Chart.yaml', 'utf8');
const fileDe = readFileSync('../CHANGELOG.de.md', 'utf8');

describe('changelog rules', () => {
	test('reads versions, sections and items, leaves out the unreleased part', () => {
		const versions = parseChangelog(
			[
				'# Changelog',
				'Intro text.',
				'## [Unveröffentlicht]',
				'',
				'## [1.1.0] – 2026-12-20',
				'### Neu',
				'- **Agenten:** legen Kunden an,',
				'  auch mit `requestId`.',
				'- Zweiter Punkt',
				'### Behoben',
				'- Ein Fehler',
				'## [1.0.0] – 2026-12-01',
				'Erste Version.'
			].join('\r\n')
		);
		expect(versions.map((v) => [v.version, v.date])).toEqual([
			['1.1.0', '2026-12-20'],
			['1.0.0', '2026-12-01']
		]);
		expect(versions[0].sections.map((s) => [s.title, s.items.length])).toEqual([
			['Neu', 2],
			['Behoben', 1]
		]);
		expect(versions[0].sections[0].items[0]).toEqual([
			{ text: 'Agenten:', strong: true },
			{ text: ' legen Kunden an, auch mit ' },
			{ text: 'requestId', code: true },
			{ text: '.' }
		]);
		expect(versions[1].sections).toEqual([{ title: '', items: [[{ text: 'Erste Version.' }]] }]);
	});

	test('a lone asterisk stays text', () => {
		expect(changelogSpans('a * b ** c')).toEqual([{ text: 'a * b ** c' }]);
	});

	test('the build version names its release', () => {
		expect(releaseOf('0.2.0+2e3721d')).toBe('0.2.0');
		expect(releaseOf('0.2.0')).toBe('0.2.0');
	});

	test('CHANGELOG.md has a dated section for the version in webui/package.json', () => {
		const current = parseChangelog(file).find((v) => v.version === pkg.version);
		expect(current, `## [${pkg.version}] in CHANGELOG.md`).toBeTruthy();
		expect(current!.date).toMatch(/^\d{4}-\d{2}-\d{2}$/);
		expect(current!.sections.length).toBeGreaterThan(0);
	});

	test('the Helm chart installs the image of this version', () => {
		expect(chart).toContain(`\nversion: ${pkg.version}\nappVersion: '${pkg.version}'\n`);
	});

	test('the English and the German changelog have the same versions and dates', () => {
		const versions = (text: string) =>
			parseChangelog(text).map((v) => ({
				version: v.version,
				date: v.date,
				sections: v.sections.length
			}));
		expect(versions(fileDe)).toEqual(versions(file));
		// Both keep a part for what is not released yet.
		expect(file).toMatch(/^## \[Unreleased\]/m);
		expect(fileDe).toMatch(/^## \[Unveröffentlicht\]/m);
	});
});
