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

/** Picks a food in a recipe line's search (my foods and reference foods, searched as one types). */
export async function pickFood(page: Page, label: string, query: string, option: string | RegExp) {
  await expect(page.getByRole('listbox')).toHaveCount(0)
  await page.getByLabel(label, { exact: true }).click()
  await page.getByPlaceholder('Nom (riz, œuf, carotte…)').fill(query)
  // Options also carry a description (group, kcal): match the name at the start.
  const name = typeof option === 'string' ? new RegExp(`^${option.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}(\\s|$)`) : option
  await page.getByRole('option', { name }).click()
  await expect(page.getByRole('listbox')).toHaveCount(0)
}

/** Adds one of the user's own foods from the "Mes aliments" page (opened from the menu). */
export async function addOwnFood(page: Page, name: string, values: [string, string, string, string], piece = false) {
  await page.getByRole('button', { name: 'Menu du compte' }).click()
  await page.getByRole('button', { name: 'Mes aliments' }).click()
  await expect(page).toHaveURL(/\/aliments$/)
  await page.getByRole('button', { name: 'Nouveau', exact: true }).click()
  const sheet = page.getByRole('dialog', { name: 'Nouvel aliment' })
  await sheet.getByLabel('Nom', { exact: true }).fill(name)
  if (piece) await choose(page, 'Compté', 'À la pièce : valeurs par pièce')
  for (const [n, label] of ['kcal', 'Protéines g', 'Glucides g', 'Lipides g'].entries()) await sheet.getByLabel(label, { exact: true }).fill(values[n]!)
  await sheet.getByRole('button', { name: 'Enregistrer' }).click()
  await expect(page.locator('.ingrow', { hasText: name })).toContainText(piece ? '/ pièce' : '/ 100 g')
}
