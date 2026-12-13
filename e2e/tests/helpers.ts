import { expect, type Page } from '@playwright/test'

export const user = process.env.E2E_USER ?? 'e2e@exemple.fr'
export const password = process.env.E2E_PASSWORD ?? 'mot de passe e2e'

/** Unique suffix so tests can re-run against the same database. */
export const uid = () => Math.random().toString(36).slice(2, 7)

export async function login(page: Page) {
  await page.goto('/')
  await page.getByLabel('Adresse e-mail', { exact: true }).fill(user)
  await page.getByLabel('Mot de passe', { exact: true }).fill(password)
  await page.getByRole('button', { name: 'Se connecter' }).click()
  await expect(page.getByRole('tab', { name: 'Jour', exact: true })).toBeVisible()
}

/** Picks an option in a Nuxt UI select (a listbox, not a native <select>). */
export async function choose(page: Page, label: string, option: string) {
  // A list still closing (the previous pick) would show the same option twice.
  await expect(page.getByRole('listbox')).toHaveCount(0)
  await page.getByLabel(label, { exact: true }).click()
  await page.getByRole('option', { name: option, exact: true }).click()
  await expect(page.getByRole('listbox')).toHaveCount(0)
}
