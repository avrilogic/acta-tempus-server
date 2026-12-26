import { readFileSync } from 'node:fs';
import { test, expect } from '@playwright/test';
import { login, SEED } from './helpers';

/** The page "Was ist neu" from the user menu (docu/release.md); its rules: tests/rules/changelog.test.ts. */

const pkg = JSON.parse(readFileSync('package.json', 'utf8')) as { version: string };

test('the user menu opens "Was ist neu" with the running version', async ({ page }) => {
	await login(page, SEED.member);
	await page.getByTestId('user-menu').click();
	await expect(page.getByTestId('user-menu-changelog')).toContainText(pkg.version);
	await page.getByTestId('user-menu-changelog').click();
	await expect(page).toHaveURL(/\/changelog$/);
	await expect(page.getByTestId('changelog-running')).toContainText(pkg.version);
	const current = page.locator(`[data-testid="changelog-version"][data-version="${pkg.version}"]`);
	await expect(current).toBeVisible();
	await expect(current).toContainText('Diese Version');
	await expect(current.getByRole('listitem').first()).toBeVisible();
	// German for a German interface, from CHANGELOG.de.md.
	await expect(current).toContainText('Neu');
	await expect(current).not.toContainText('New');
});
