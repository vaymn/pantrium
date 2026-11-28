import { expect, type Page } from '@playwright/test'

export const user = process.env.E2E_USER ?? 'e2e'
export const password = process.env.E2E_PASSWORD ?? 'mot de passe e2e'

/** Unique suffix so tests can re-run against the same database. */
export const uid = () => Math.random().toString(36).slice(2, 7)

export async function login(page: Page) {
  await page.goto('/')
  await page.getByLabel('Nom', { exact: true }).fill(user)
  await page.getByLabel('Mot de passe', { exact: true }).fill(password)
  await page.getByRole('button', { name: 'Se connecter' }).click()
  await expect(page.getByRole('button', { name: 'Jour', exact: true })).toBeVisible()
}
