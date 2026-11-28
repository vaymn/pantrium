import { expect, test } from '@playwright/test'
import { login, uid } from './helpers'

test('wrong password is refused', async ({ page }) => {
  await page.goto('/')
  await page.getByLabel('Nom').fill('e2e')
  await page.getByLabel('Mot de passe').fill('pas le bon')
  await page.getByRole('button', { name: 'Se connecter' }).click()
  await expect(page.getByText('nom ou mot de passe incorrect')).toBeVisible()
})

test('add a meal manually', async ({ page }) => {
  await login(page)
  const name = `Salade ${uid()}`
  await page.getByRole('button', { name: '+ Ajouter un repas' }).click()
  await page.getByLabel('Nom', { exact: true }).fill(name)
  await page.getByLabel('kcal').fill('420')
  await page.getByLabel('Protéines g').fill('20')
  await page.getByLabel('Glucides g').fill('30')
  await page.getByLabel('Lipides g').fill('22')
  await page.getByRole('button', { name: 'Enregistrer' }).click()
  await expect(page.locator('.meal', { hasText: name })).toContainText('420 kcal')
})

test('blank macro fields are rejected', async ({ page }) => {
  await login(page)
  await page.getByRole('button', { name: '+ Ajouter un repas' }).click()
  await page.getByLabel('Nom', { exact: true }).fill('Incomplet')
  await page.getByRole('button', { name: 'Enregistrer' }).click()
  await expect(page.getByText('Renseigne kcal, protéines, glucides et lipides')).toBeVisible()
})

test('recipe: ingredients, cook, eat a portion', async ({ page }, info) => {
  await login(page)
  const id = uid()
  await page.getByRole('button', { name: 'Recettes' }).click()

  for (const [name, kcal, p, c, f] of [
    [`Lentilles ${id}`, '340', '24', '50', '1.5'],
    [`Oignon ${id}`, '40', '1.1', '9', '0.1'],
  ]) {
    await page.locator('.week-head', { hasText: 'Ingrédients' }).getByRole('button', { name: '+ Nouveau' }).click()
    await page.getByLabel('Nom').fill(name)
    await page.getByLabel('kcal').fill(kcal)
    await page.getByLabel('Protéines g').fill(p)
    await page.getByLabel('Glucides g').fill(c)
    await page.getByLabel('Lipides g').fill(f)
    await page.getByRole('button', { name: 'Enregistrer' }).click()
    await expect(page.locator('.ingrow', { hasText: name })).toBeVisible()
  }

  const recipe = `Dahl ${id}`
  await page.locator('.week-head', { hasText: 'Recettes' }).getByRole('button', { name: '+ Nouvelle' }).click()
  await page.getByLabel('Nom', { exact: true }).fill(recipe)
  await page.getByLabel('Portions').fill('4')
  await page.getByRole('button', { name: '+ Ingrédient' }).click()
  await page.getByLabel('Ingrédient 1', { exact: true }).selectOption({ label: `Lentilles ${id}` })
  await page.getByLabel("Quantité en grammes de l'ingrédient 1").fill('300')
  await page.getByRole('button', { name: '+ Ingrédient' }).click()
  await page.getByLabel('Ingrédient 2', { exact: true }).selectOption({ label: `Oignon ${id}` })
  await page.getByLabel("Quantité en grammes de l'ingrédient 2").fill('220')
  // 300 g lentils + 220 g onion = 1108 kcal, 277 per portion.
  await expect(page.getByText('Par portion : 277 kcal')).toBeVisible()
  await page.screenshot({ path: info.outputPath('recipe-editor.png') })
  await page.getByRole('button', { name: 'Enregistrer' }).click()

  const card = page.locator('.recipe', { hasText: recipe })
  await expect(card).toContainText('277 kcal')
  await card.getByRole('button', { name: 'Je cuisine' }).click()
  await card.getByRole('button', { name: 'Augmenter la quantité' }).click()
  await expect(card.getByLabel('Portions')).toHaveValue('6')
  await card.getByRole('button', { name: 'Cuisiner', exact: true }).click()
  await expect(page.getByText(`${recipe} : 6 portions ajoutées`)).toBeVisible()
  await page.screenshot({ path: info.outputPath('recipes-tab.png'), fullPage: true })

  await page.getByRole('button', { name: 'Jour', exact: true }).click()
  const dish = page.locator('.dishrow', { hasText: recipe })
  await expect(dish).toContainText('6/6')
  await dish.getByRole('button', { name: 'Manger' }).click()
  await expect(dish).toContainText('5/6')
  await expect(page.locator('.meal', { hasText: recipe })).toContainText('277 kcal')
})

test('history: periods, tooltip and table', async ({ page }, info) => {
  await login(page)
  await page.getByRole('button', { name: 'Historique' }).click()
  await expect(page.getByText('Calories', { exact: true })).toBeVisible()
  await page.getByRole('button', { name: '30 jours' }).click()
  await page.locator('.chart .hit').last().focus()
  await expect(page.locator('.tooltip').first()).toContainText('objectif')
  await page.screenshot({ path: info.outputPath('history.png'), fullPage: true })
  await page.getByRole('button', { name: 'Tableau' }).click()
  await expect(page.locator('table tbody tr')).toHaveCount(30)
})

test('no horizontal overflow on any tab', async ({ page }) => {
  await login(page)
  for (const tab of ['Jour', 'Historique', 'Recettes']) {
    await page.getByRole('button', { name: tab, exact: true }).click()
    await page.waitForTimeout(200)
    const overflow = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth)
    expect(overflow, `${tab} overflows by ${overflow}px`).toBeLessThanOrEqual(0)
  }
  await page.getByRole('button', { name: 'Compte et accès MCP' }).click()
  await expect(page.getByRole('button', { name: 'Se déconnecter' })).toBeInViewport()
})
