import { expect, test } from '@playwright/test'
import { addOwnFood, choose, login, password, pickFood, uid, user } from './helpers'

test('wrong password is refused', async ({ page }) => {
  await page.goto('/')
  await page.getByLabel('Adresse e-mail', { exact: true }).fill(user)
  await page.getByLabel('Mot de passe', { exact: true }).fill('pas le bon')
  await page.getByRole('button', { name: 'Se connecter' }).click()
  await expect(page.getByText('adresse e-mail ou mot de passe incorrect')).toBeVisible()
})

test('add a meal manually', async ({ page }) => {
  await login(page)
  const name = `Salade ${uid()}`
  await page.getByRole('button', { name: 'Ajouter un repas' }).click()
  await page.getByLabel('Nom', { exact: true }).fill(name)
  await page.getByLabel('kcal', { exact: true }).fill('420')
  await page.getByLabel('Protéines g', { exact: true }).fill('20')
  await page.getByLabel('Glucides g', { exact: true }).fill('30')
  await page.getByLabel('Lipides g', { exact: true }).fill('22')
  await page.getByRole('button', { name: 'Enregistrer' }).click()
  await expect(page.locator('.meal', { hasText: name })).toContainText('420 kcal')
  await page.screenshot({ path: test.info().outputPath('day.png'), fullPage: true })
})

test('blank macro fields are rejected', async ({ page }) => {
  await login(page)
  await page.getByRole('button', { name: 'Ajouter un repas' }).click()
  await page.getByLabel('Nom', { exact: true }).fill('Incomplet')
  await page.getByRole('button', { name: 'Enregistrer' }).click()
  await expect(page.getByText('Renseigne kcal, protéines, glucides et lipides')).toBeVisible()
})

test('recipe: ingredients, cook, eat a portion', async ({ page }, info) => {
  await login(page)
  const id = uid()
  await page.getByRole('group', { name: 'Vue' }).getByRole('tab', { name: 'Recettes' }).click()

  // My foods: lentils by weight (per 100 g), onions by piece (per onion).
  await addOwnFood(page, `Lentilles ${id}`, ['340', '24', '50', '1.5'])
  await addOwnFood(page, `Oignon ${id}`, ['44', '1.21', '9.9', '0.11'], true)

  const recipe = `Dahl ${id}`
  await page.getByRole('group', { name: 'Vue' }).getByRole('tab', { name: 'Recettes' }).click()
  await page.getByRole('button', { name: 'Nouvelle', exact: true }).click()
  await page.getByLabel('Nom', { exact: true }).fill(recipe)
  await page.getByLabel('Portions', { exact: true }).fill('4')
  // A usual slot that the test later overrides: proves both the prefill and the user's choice.
  await choose(page, 'Moment habituel', 'Dîner')
  await pickFood(page, 'Aliment de la ligne 1', `lentilles ${id}`, `Lentilles ${id}`)
  await page.getByLabel(`Quantité de Lentilles ${id}`, { exact: true }).fill('300')
  await page.getByRole('button', { name: 'Ingrédient', exact: true }).click()
  await pickFood(page, 'Aliment de la ligne 2', `oignon ${id}`, `Oignon ${id}`)
  await page.getByLabel(`Quantité de Oignon ${id}`, { exact: true }).fill('2')
  // 300 g lentils (1020 kcal) + 2 onions (88 kcal) = 1108 kcal, 277 per portion.
  await expect(page.getByText('Par portion : 277 kcal')).toBeVisible()

  // Steps list the recipe lines they use, the lentils split over two steps.
  await page.getByRole('button', { name: 'Étape', exact: true }).click()
  await page.getByLabel('Étape 1', { exact: true }).fill('Rincer et cuire les lentilles')
  await choose(page, "Ajouter un ingrédient à l'étape 1", `Lentilles ${id}`)
  await page.getByLabel(`Quantité de Lentilles ${id} à l'étape 1`, { exact: true }).fill('200')
  // After a pick, the select shows its label again, not the ingredient's id.
  await expect(page.getByLabel("Ajouter un ingrédient à l'étape 1")).toHaveText('+ ingrédient utilisé')
  await expect(page.getByText(`Pas encore utilisé dans une étape : Oignon ${id}`)).toBeVisible()
  await page.getByRole('button', { name: 'Étape', exact: true }).click()
  await page.getByLabel('Étape 2', { exact: true }).fill('Ajouter l\'oignon et le reste')
  await choose(page, "Ajouter un ingrédient à l'étape 2", `Oignon ${id}`)
  await choose(page, "Ajouter un ingrédient à l'étape 2", `Lentilles ${id}`)
  await page.getByLabel(`Quantité de Lentilles ${id} à l'étape 2`, { exact: true }).fill('100')
  await expect(page.getByText('Pas encore utilisé dans une étape')).toHaveCount(0)
  // Taking the onion out of the recipe flags its link in step 2 (left out at save); a new onion
  // line is another line, not linked.
  await page.getByRole('button', { name: `Retirer Oignon ${id}`, exact: true }).click()
  await expect(page.getByText(`Oignon ${id} n'est plus dans la recette : retiré de l'étape 2 à l'enregistrement.`)).toBeVisible()
  await expect(page.getByLabel(`Quantité de Lentilles ${id} à l'étape 2`)).toHaveValue('100')
  await page.getByRole('button', { name: 'Ingrédient', exact: true }).click()
  await pickFood(page, 'Aliment de la ligne 2', `oignon ${id}`, `Oignon ${id}`)
  await page.getByLabel(`Quantité de Oignon ${id}`, { exact: true }).fill('2')
  await page.getByRole('button', { name: `Retirer Oignon ${id} de l'étape 2` }).click()
  await expect(page.getByText("n'est plus dans la recette")).toHaveCount(0)
  await choose(page, "Ajouter un ingrédient à l'étape 2", `Oignon ${id}`)
  // Partial quantities over the recipe's are refused at save.
  await page.getByLabel(`Quantité de Lentilles ${id} à l'étape 2`, { exact: true }).fill('101')
  await page.getByRole('button', { name: 'Enregistrer' }).click()
  await expect(page.getByText('les quantités des étapes dépassent celle de la recette (300 g)')).toBeVisible()
  await page.getByLabel(`Quantité de Lentilles ${id} à l'étape 2`, { exact: true }).fill('100')
  // Step quantity fields line up whatever their unit (g, pièce(s)).
  const lefts = await page.locator('.linkrow input').evaluateAll((els) => els.map((e) => Math.round(e.getBoundingClientRect().left)))
  expect(new Set(lefts).size, `step quantity fields at ${lefts}`).toBe(1)
  await page.screenshot({ path: info.outputPath('recipe-editor.png'), fullPage: true })
  await page.getByRole('button', { name: 'Enregistrer' }).click()

  const card = page.locator('.recipe', { hasText: recipe })
  // Simplified card: portions, kcal per portion, steps, ingredient names; no action buttons.
  await expect(card).toContainText('4 portions · 277 kcal / portion · 2 étapes')
  await expect(card).toContainText(`Lentilles ${id}, Oignon ${id}`)
  await expect(card.getByRole('button')).toHaveCount(1)
  await card.click()
  // The recipe card shows quantities for any number of portions: 4 → 6 is × 1.5.
  const detail = page.getByRole('dialog', { name: recipe })
  // French decimal comma everywhere.
  await expect(detail).toContainText('P 18,6')
  await expect(detail).not.toContainText('18.6')
  await expect(detail.locator('.qtyrow')).toHaveText([`Lentilles ${id}300 g`, `Oignon ${id}2 pièces`])
  // Half-portion steps: four clicks from 4 to 6.
  for (let n = 0; n < 4; n++) await detail.getByRole('button', { name: 'Plus de portions' }).click()
  await expect(detail.getByLabel('Portions', { exact: true })).toHaveValue('6')
  await expect(detail.locator('.qtyrow')).toHaveText([`Lentilles ${id}450 g`, `Oignon ${id}3 pièces`])
  await expect(detail).toContainText(/Total : 1\s662 kcal/)
  // Step ingredients follow the portions too: 200 g → 300 g, the whole onion 220 g → 330 g.
  await expect(detail.locator('.stepitems')).toHaveText([`Lentilles ${id} 300 g`, `Lentilles ${id} 150 g · Oignon ${id} 3 pièces`])
  await detail.getByRole('button', { name: /Revenir à 4/ }).click()
  await expect(detail.locator('.qtyrow').first()).toContainText('300 g')
  // An invalid count disables cooking and says why.
  await detail.getByLabel('Portions', { exact: true }).fill('0.3')
  await expect(detail.getByText('Un nombre positif de portions')).toBeVisible()
  await expect(detail.getByRole('button', { name: 'Je cuisine', exact: true })).toBeDisabled()
  await detail.getByLabel('Portions', { exact: true }).fill('6')
  await page.screenshot({ path: info.outputPath('recipe-detail.png') })
  await expect(detail.getByRole('button', { name: 'Je cuisine 6 portions' })).toBeEnabled()
  // Two submissions in the same tick (a double Enter before the button re-renders as loading):
  // cook() guards on busy, so only one dish is created.
  await detail.getByLabel('Portions', { exact: true }).evaluate((el: HTMLInputElement) => {
    el.form!.requestSubmit()
    el.form!.requestSubmit()
  })
  await expect(page.getByText(`${recipe} : 6 portions ajoutées`).first()).toBeVisible()
  await page.screenshot({ path: info.outputPath('recipes-tab.png'), fullPage: true })

  await page.getByRole('tab', { name: 'Jour', exact: true }).click()
  const dish = page.locator('.dishrow', { hasText: recipe })
  await expect(dish).toHaveCount(1)
  await expect(dish).toContainText('6/6')
  // Manger opens the add-meal form prefilled; closing it consumes nothing.
  await dish.getByRole('button', { name: 'Manger' }).click()
  const form = page.getByRole('dialog', { name: 'Ajouter un repas' })
  await expect(form).toContainText(recipe)
  await expect(form.getByLabel('Moment', { exact: true })).toContainText('Dîner')
  await form.getByRole('button', { name: 'Fermer' }).click()
  await expect(form).toBeHidden()
  // Reload: the stock shown comes from the server, so nothing was consumed in the background.
  await page.reload()
  await expect(page.getByRole('tab', { name: 'Jour', exact: true })).toBeVisible()
  await expect(dish).toContainText('6/6')
  await dish.getByRole('button', { name: 'Manger' }).click()
  await choose(page, 'Moment', 'Petit-déjeuner')
  await form.getByRole('button', { name: 'Enregistrer' }).click()
  await expect(form).toBeHidden()
  await expect(dish).toContainText('5/6')
  await expect(page.locator('.slot', { hasText: 'Petit-déjeuner' })).toContainText(recipe)
  await expect(page.locator('.meal', { hasText: recipe })).toContainText('277 kcal')
})

test('history: periods, tooltip and table', async ({ page }, info) => {
  await login(page)
  await page.getByRole('tab', { name: 'Historique' }).click()
  await expect(page.locator('.chart:not(.wchart)').first()).toContainText('Calories')
  // Four tiles, activity as a period total; macro averages on one line below.
  const tiles = page.locator('.tiles > *')
  await expect(tiles).toHaveCount(4)
  await expect(tiles.nth(3)).toContainText('kcal dépensées au total')
  // Visible letters P/G/L carry the full name for screen readers (sr-only, so present in the text).
  await expect(page.locator('.macro-avg')).toContainText(/Pprotéines [\d\s,]+ g ·\s+Gglucides [\d\s,]+ g ·\s+Llipides [\d\s,]+ g par jour noté/)
  if (info.project.name === 'desktop') {
    await expect(page.locator('.chart:not(.wchart)')).toHaveCount(4)
    await expect(page.getByRole('tab', { name: 'Lipides' })).toHaveCount(0)
    await expect(page.getByRole('group', { name: 'Mesure' })).toHaveCount(0)
  } else {
    // Phones: one chart, the metric picked with pills, kept when coming back to the tab.
    await expect(page.locator('.chart:not(.wchart)')).toHaveCount(1)
    await expect(page.getByRole('group', { name: 'Mesure' })).toBeVisible()
    await page.getByRole('tab', { name: 'Lipides' }).click()
    await expect(page.locator('.chart:not(.wchart)')).toHaveCount(1)
    await expect(page.locator('.chart:not(.wchart)')).toContainText('Lipides')
    await page.getByRole('tab', { name: 'Jour', exact: true }).click()
    await page.getByRole('tab', { name: 'Historique' }).click()
    await expect(page.locator('.chart:not(.wchart)')).toContainText('Lipides')
    await page.getByRole('tab', { name: 'Calories' }).click()
  }
  await page.getByRole('tab', { name: '30 jours' }).click()
  await page.locator('.chart:not(.wchart) .hit').last().focus()
  await expect(page.locator('.chart:not(.wchart) .tooltip').first()).toContainText('objectif')
  await page.screenshot({ path: info.outputPath('history.png'), fullPage: true })
  await page.getByRole('button', { name: 'Tableau' }).click()
  await expect(page.locator('table tbody tr')).toHaveCount(30)
})

test('no horizontal overflow on any tab', async ({ page }, info) => {
  test.skip(info.project.name === 'desktop', 'only meaningful on a phone-width viewport')
  await login(page)
  // Wait for each tab's own content before measuring.
  const ready = { Jour: '.layout', Historique: '.chart svg', Recettes: '.recipes-list', Plats: '.dishes' }
  for (const [tab, selector] of Object.entries(ready)) {
    await page.getByRole('tab', { name: tab, exact: true }).click()
    await expect(page.locator(selector).first()).toBeVisible()
    await expect
      .poll(() => page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth), { message: `${tab} overflows` })
      .toBeLessThanOrEqual(0)
  }
  // A narrow phone (360 px): the five tabs and the menu still fit.
  await page.setViewportSize({ width: 360, height: 740 })
  await expect.poll(() => page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth), { message: '360 px overflows' }).toBeLessThanOrEqual(0)
  await expect(page.getByRole('button', { name: 'Menu du compte' })).toBeInViewport()
  await page.screenshot({ path: info.outputPath('tabs-360.png') })
  await page.getByRole('button', { name: 'Menu du compte' }).click()
  await expect(page.getByRole('button', { name: 'Se déconnecter' })).toBeInViewport()
  await expect(page.getByTestId('version')).toHaveText(/^Pantrium \d+\.\d+\.\d+/)
})

test('theme picker overrides the system and is remembered', async ({ page }, info) => {
  await login(page)
  const bg = () => page.evaluate(() => getComputedStyle(document.body).backgroundColor)
  const systemBg = await bg()
  const opposite = info.project.name === 'mobile-dark' ? 'Clair' : 'Sombre'
  await page.getByRole('button', { name: 'Menu du compte' }).click()
  await page.getByRole('group', { name: 'Thème' }).getByRole('button', { name: opposite }).click()
  await expect.poll(bg).not.toBe(systemBg)
  await page.screenshot({ path: info.outputPath(`theme-${opposite}.png`), fullPage: true })
  await page.reload()
  await expect(page.getByRole('tab', { name: 'Jour', exact: true })).toBeVisible()
  await expect.poll(bg).not.toBe(systemBg)
  await page.getByRole('button', { name: 'Menu du compte' }).click()
  await page.getByRole('group', { name: 'Thème' }).getByRole('button', { name: 'Auto' }).click()
  await expect.poll(bg).toBe(systemBg)
})

test('a line typed in the recipe editor stays in its recipe', async ({ page }) => {
  await login(page)
  const id = uid()
  await page.getByRole('group', { name: 'Vue' }).getByRole('tab', { name: 'Recettes' }).click()
  await page.getByRole('button', { name: 'Nouvelle', exact: true }).click()
  const recipe = page.getByRole('dialog', { name: 'Nouvelle recette' })
  await recipe.getByLabel('Nom', { exact: true }).fill(`Omelette ${id}`)
  await recipe.getByLabel('Portions', { exact: true }).fill('1')
  // Typed in the search, then "Créer": the line takes that name and its values open.
  await recipe.getByLabel('Aliment de la ligne 1', { exact: true }).click()
  await page.getByPlaceholder('Nom (riz, œuf, carotte…)').fill(`Œuf maison ${id}`)
  await page.getByRole('option', { name: `Créer "Œuf maison ${id}"` }).click()
  const name = `Œuf maison ${id}`
  await expect(recipe.getByLabel('Nom de la ligne 1')).toHaveValue(name)
  await expect(recipe.getByText('Valeurs saisies')).toBeVisible()
  await recipe.getByRole('button', { name: 'Enregistrer' }).click()
  await expect(recipe.getByText(`${name} : indique une quantité positive.`)).toBeVisible()
  await choose(page, `Compter ${name}`, 'À la pièce')
  await recipe.getByLabel(`Quantité de ${name}`, { exact: true }).fill('3')
  await recipe.getByLabel(`kcal de ${name}`).fill('80')
  await recipe.getByLabel(`Protéines g de ${name}`).fill('7')
  await recipe.getByLabel(`Glucides g de ${name}`).fill('0.5')
  await recipe.getByLabel(`Lipides g de ${name}`).fill('5.5')
  await expect(recipe.getByText('Par portion : 240 kcal')).toBeVisible()
  await recipe.getByRole('button', { name: 'Enregistrer' }).click()
  await expect(recipe).toBeHidden()
  await expect(page.locator('.recipe', { hasText: `Omelette ${id}` })).toContainText('240 kcal / portion')
  // It is not added to my foods.
  await page.getByRole('button', { name: 'Menu du compte' }).click()
  await page.getByRole('button', { name: 'Mes aliments' }).click()
  await expect(page.getByRole('heading', { name: 'Mes aliments' })).toBeVisible()
  await expect(page.locator('.ingrow', { hasText: name })).toHaveCount(0)
})

test('recipe lines copy their food: my foods, reference foods, taken again', async ({ page }, info) => {
  await login(page)
  const id = uid()
  await addOwnFood(page, `Carotte ${id}`, ['36', '0.8', '6.5', '0.2'])

  await page.getByRole('group', { name: 'Vue' }).getByRole('tab', { name: 'Recettes' }).click()
  await page.getByRole('button', { name: 'Nouvelle', exact: true }).click()
  const recipe = page.getByRole('dialog', { name: 'Nouvelle recette' })
  await recipe.getByLabel('Nom', { exact: true }).fill(`Riz sauté ${id}`)
  await recipe.getByLabel('Portions', { exact: true }).fill('2')
  // 1. One of mine, found by typing without accents.
  await pickFood(page, 'Aliment de la ligne 1', `carotte ${id}`, `Carotte ${id}`)
  await recipe.getByLabel(`Quantité de Carotte ${id}`, { exact: true }).fill('100')
  await expect(recipe.getByText(`Mes aliments · Carotte ${id}`)).toBeVisible()
  // 2. A reference food, by weight, renamed on the line.
  await recipe.getByRole('button', { name: 'Ingrédient', exact: true }).click()
  await recipe.getByLabel('Aliment de la ligne 2', { exact: true }).click()
  await page.getByPlaceholder('Nom (riz, œuf, carotte…)').fill('riz test cuit')
  await expect(page.getByText(/Aliments de référence/)).toBeVisible()
  await page.screenshot({ path: `results/ingredient-search-${info.project.name}.png` })
  await page.getByRole('option', { name: /^Riz basmati test, cuit.*100 g/ }).click()
  await recipe.getByLabel('Nom de la ligne 2').fill('Riz basmati')
  await recipe.getByLabel('Quantité de Riz basmati', { exact: true }).fill('300')
  // 3. A reference food by piece: 50 g eggs.
  await recipe.getByRole('button', { name: 'Ingrédient', exact: true }).click()
  await pickFood(page, 'Aliment de la ligne 3', 'OEUF test', /^Œuf test, cru.*100 g/)
  await recipe.getByRole('button', { name: 'Valeurs de Œuf test, cru', exact: true }).click()
  await choose(page, 'Compter Œuf test, cru', 'À la pièce')
  await recipe.getByLabel("Poids d'une pièce de Œuf test, cru").fill('50')
  await recipe.getByLabel('Quantité de Œuf test, cru', { exact: true }).fill('2')
  // 36 + 390 + 2 × 70 = 566 kcal, 283 per portion.
  await expect(recipe.getByText('Par portion : 283 kcal')).toBeVisible()
  await expect(recipe.getByText('Ciqual · Œuf test, cru · 50 g la pièce')).toBeVisible()
  await page.screenshot({ path: `results/recipe-foods-${info.project.name}.png` })
  await recipe.getByRole('button', { name: 'Enregistrer' }).click()
  await expect(recipe).toBeHidden()
  const card = page.locator('.recipe', { hasText: `Riz sauté ${id}` })
  await expect(card).toContainText('283 kcal / portion')
  await expect(card).toContainText(`Carotte ${id}, Riz basmati, Œuf test, cru`)

  // Changing my carrot does not change the recipe…
  await page.getByRole('button', { name: 'Menu du compte' }).click()
  await page.getByRole('button', { name: 'Mes aliments' }).click()
  await page.locator('.ingrow', { hasText: `Carotte ${id}` }).click()
  await page.getByRole('dialog', { name: "Modifier l'aliment" }).getByLabel('kcal', { exact: true }).fill('236')
  await page.getByRole('dialog', { name: "Modifier l'aliment" }).getByRole('button', { name: 'Enregistrer' }).click()
  await page.getByRole('group', { name: 'Vue' }).getByRole('tab', { name: 'Recettes' }).click()
  await expect(card).toContainText('283 kcal / portion')
  // …until its values are taken again; values typed over a copy are flagged.
  await card.click()
  await page.getByRole('dialog', { name: `Riz sauté ${id}` }).getByRole('button', { name: 'Modifier' }).click()
  const editor = page.getByRole('dialog', { name: 'Modifier la recette' })
  await editor.getByRole('button', { name: `Reprendre les valeurs de Carotte ${id}` }).click()
  await expect(editor.getByText('Par portion : 383 kcal')).toBeVisible()
  await editor.getByRole('button', { name: 'Valeurs de Riz basmati', exact: true }).click()
  await editor.getByLabel('kcal de Riz basmati').fill('140')
  await expect(editor.getByText('valeurs modifiées')).toBeVisible()
  await page.screenshot({ path: info.outputPath('recipe-lines.png'), fullPage: true })
  await editor.getByRole('button', { name: 'Enregistrer' }).click()
  await expect(editor).toBeHidden()
  // 236 + 420 + 140 = 796 kcal, 398 per portion.
  await expect(card).toContainText('398 kcal / portion')
})

test('calendar: month grid, day summary, open a day', async ({ page }, info) => {
  await login(page)
  // The P / G / L legend only where the cells draw macro bars (not on phones).
  await page.getByRole('tab', { name: 'Calendrier' }).click()
  await expect(page.locator('.cal-legend-macros')).toHaveCount(1)
  await expect(page.locator('.cal-legend-macros')).toBeVisible({ visible: !info.project.name.startsWith('mobile') })
  await page.getByRole('tab', { name: 'Jour', exact: true }).click()
  // Everything date-related comes from the browser (Europe/Paris), in one call: the test runner
  // may be in another time zone, and separate clocks could straddle midnight.
  const { today, month, longDay } = await page.evaluate(() => {
    const d = new Date()
    return {
      today: new Date(d.getTime() - d.getTimezoneOffset() * 60000).toISOString().slice(0, 10),
      month: d.toLocaleDateString('fr-FR', { month: 'long', year: 'numeric' }),
      longDay: d.toLocaleDateString('fr-FR', { weekday: 'long', day: 'numeric', month: 'long' }),
    }
  })
  const name = `Calendrier ${uid()}`
  const meal = { day: today, slot: 'lunch', name, kcal: 640, protein: 40, carbs: 70, fat: 20 }
  expect((await page.request.post('/api/meals', { data: meal })).ok()).toBeTruthy()
  const act = { day: today, name: 'Vélo', minutes: 30, kcal: 250 }
  expect((await page.request.post('/api/activities', { data: act })).ok()).toBeTruthy()

  await page.getByRole('tab', { name: 'Calendrier' }).click()
  await expect(page.getByRole('heading', { name: new RegExp(month, 'i') })).toBeVisible()
  await expect(page.getByRole('button', { name: 'Mois suivant' })).toBeDisabled()

  const cell = page.getByRole('button', { name: new RegExp(`^${longDay} :`) })
  await expect(cell).toHaveAttribute('aria-label', /kcal sur/)
  await expect(cell).toHaveAttribute('aria-label', /activité/)
  await page.screenshot({ path: info.outputPath('calendar.png'), fullPage: true })

  // Previous month and back.
  await page.getByRole('button', { name: 'Mois précédent' }).click()
  await expect(page.getByRole('heading', { name: new RegExp(month, 'i') })).toBeHidden()
  await page.getByRole('button', { name: 'Ce mois-ci' }).click()
  await expect(page.getByRole('heading', { name: new RegExp(month, 'i') })).toBeVisible()

  await cell.click()
  if (info.project.name === 'mobile-dark') {
    // Phones show the day's detail first.
    await page.screenshot({ path: info.outputPath('calendar-detail.png'), fullPage: true })
    await page.getByRole('button', { name: 'Ouvrir la journée' }).click()
  }
  await expect(page.getByRole('tab', { name: 'Jour', exact: true })).toHaveAttribute('aria-selected', 'true')
  await expect(page.locator('.meal', { hasText: name })).toBeVisible()
})

test('calendar: a moderate excess and a large one have their own colour', async ({ page }, info) => {
  await login(page)
  // Fixed totals for a past month: one day per state, for a goal of 2000 kcal.
  const kcal = [1500, 2000, 2400, 2700]
  await page.route(/\/api\/days\?from=2026-10-01/, (route) =>
    route.fulfill({
      json: kcal.map((k, i) => ({
        day: `2026-10-0${i + 1}`, kcal: k, protein: 100, carbs: 200, fat: 70, burned: 0, activity_count: 0,
        goal_kcal: 2000, goal_protein: 140, goal_carbs: 240, goal_fat: 75,
      })),
    }),
  )
  await page.goto('/calendrier/2026-10')
  const states = ['sous l’objectif', 'dans la cible', 'au-dessus, jusqu’à 25 %', 'au-dessus de plus de 25 %']
  const colours: string[] = []
  for (const [i, state] of states.entries()) {
    const cell = page.locator('.cal-cell').nth(i)
    await expect(cell).toHaveAttribute('aria-label', new RegExp(`, ${state};`))
    colours.push(await cell.locator('.cal-dot').evaluate((el) => getComputedStyle(el).backgroundColor))
  }
  expect(new Set(colours).size).toBe(4)
  // Orange for the moderate excess, red for the large one, not the other way round.
  const tokens = await page.evaluate(() =>
    ['--color-orange-400', '--color-red-500'].map((name) => {
      const probe = document.createElement('span')
      probe.style.background = `var(${name})`
      document.body.append(probe)
      const colour = getComputedStyle(probe).backgroundColor
      probe.remove()
      return colour
    }),
  )
  expect(colours.slice(2)).toEqual(tokens)
  // The legend leaves the excess out.
  await expect(page.getByText('dans la cible')).toBeVisible()
  await expect(page.getByText(/au-dessus/)).toHaveCount(0)
  expect(colours).not.toContain('rgba(0, 0, 0, 0)')
  await page.screenshot({ path: info.outputPath('calendar-states.png'), fullPage: true })
})

test('recipe steps: add, reorder, read back after reload', async ({ page }, info) => {
  await login(page)
  const id = uid()
  await page.getByRole('group', { name: 'Vue' }).getByRole('tab', { name: 'Recettes' }).click()
  await page.getByRole('button', { name: 'Nouvelle', exact: true }).click()
  const sheet = page.getByRole('dialog', { name: 'Nouvelle recette' })
  await sheet.getByLabel('Nom', { exact: true }).fill(`Soupe ${id}`)
  await sheet.getByRole('button', { name: 'Étape', exact: true }).click()
  await sheet.getByLabel('Étape 1', { exact: true }).fill('Éplucher')
  // Enter in the last step adds the next one and focuses it.
  await sheet.getByLabel('Étape 1', { exact: true }).press('Enter')
  await expect(sheet.getByLabel('Étape 2', { exact: true })).toBeFocused()
  await page.keyboard.type('Mixer')
  await page.keyboard.press('Enter')
  await page.keyboard.type('Cuire 20 min')
  // Move "Cuire" above "Mixer".
  await sheet.getByRole('button', { name: "Monter l'étape 3" }).click()
  await expect(sheet.getByRole('button', { name: "Monter l'étape 2" })).toBeFocused()
  await expect(sheet.getByLabel('Étape 2', { exact: true })).toHaveValue('Cuire 20 min')
  await sheet.getByLabel('Remarques').fill('Se congèle bien')
  await page.screenshot({ path: info.outputPath('recipe-steps-editor.png') })
  await sheet.getByRole('button', { name: 'Enregistrer' }).click()

  await page.reload()
  await page.getByRole('group', { name: 'Vue' }).getByRole('tab', { name: 'Recettes' }).click()
  const card = page.locator('.recipe', { hasText: `Soupe ${id}` })
  // A recipe without ingredients says so instead of showing zeros.
  await expect(card).toContainText('Ajoute des ingrédients · 3 étapes')
  await expect(card).not.toContainText('kcal')
  await card.click()
  const shown = page.getByRole('dialog', { name: `Soupe ${id}` })
  await expect(shown.locator('ol li')).toHaveText(['Éplucher', 'Cuire 20 min', 'Mixer'])
  await expect(shown).toContainText('Se congèle bien')
  await page.screenshot({ path: info.outputPath('recipe-steps-card.png'), fullPage: true })

  await shown.getByRole('button', { name: 'Modifier' }).click()
  const edit = page.getByRole('dialog', { name: 'Modifier la recette' })
  await expect(edit.getByLabel('Étape 3', { exact: true })).toHaveValue('Mixer')
  await edit.getByRole('button', { name: "Supprimer l'étape 1" }).click()
  await expect(edit.getByLabel('Étape 1', { exact: true })).toBeFocused()
  await edit.getByRole('button', { name: 'Enregistrer' }).click()
  await expect(card.getByText('2 étapes')).toBeVisible()

  // Duplicate: the editor opens on the copy; changing it leaves the original alone.
  await card.click()
  await page.getByRole('dialog', { name: `Soupe ${id}` }).getByRole('button', { name: 'Dupliquer' }).click()
  const copy = page.getByRole('dialog', { name: 'Modifier la recette' })
  await expect(copy.getByLabel('Nom', { exact: true })).toHaveValue(`Soupe ${id} (copie)`)
  await expect(copy.getByLabel('Étape 2', { exact: true })).toHaveValue('Mixer')
  await expect(copy.getByLabel('Remarques')).toHaveValue('Se congèle bien')
  await copy.getByLabel('Nom', { exact: true }).fill(`Soupe froide ${id}`)
  await copy.getByRole('button', { name: "Supprimer l'étape 2" }).click()
  await copy.getByRole('button', { name: 'Enregistrer' }).click()
  await expect(page.locator('.recipe', { hasText: `Soupe froide ${id}` })).toContainText('1 étape')
  const original = page.locator('.recipe').filter({ has: page.getByText(`Soupe ${id}`, { exact: true }) })
  await expect(original).toContainText('2 étapes')
})

test('cooking mode: ingredients, one step at a time, resume, then cook', async ({ page }, info) => {
  await login(page)
  const id = uid()
  const name = `Riz cantonais ${id}`
  const res = await page.request.post('/api/recipes', {
    data: {
      name,
      portions: 2,
      items: [{ name: `Riz ${id}`, quantity: 200, kcal: 350, protein: 7, carbs: 78, fat: 1 }],
      steps: ['Rincer le riz', { text: 'Cuire le riz', items: [{ item: 0 }] }, 'Sauter le tout'],
    },
  })
  expect(res.ok()).toBeTruthy()
  const errors: string[] = []
  page.on('pageerror', (e) => errors.push(e.message))

  await page.getByRole('group', { name: 'Vue' }).getByRole('tab', { name: 'Recettes' }).click()
  await page.locator('.recipe', { hasText: name }).click()
  const detail = page.getByRole('dialog', { name })
  await detail.getByLabel('Portions', { exact: true }).fill('4')
  await detail.getByRole('button', { name: 'Cuisiner pas à pas' }).click()

  const mode = page.getByRole('dialog').filter({ has: page.getByRole('button', { name: 'Précédente' }) })
  await expect(mode).toContainText('Ingrédients · 4 portions')
  await expect(mode.locator('.cookcheck')).toHaveText([`Riz ${id}400 g`])
  await mode.getByRole('checkbox').click()

  // Keyboard, then buttons (or a swipe on the phone).
  await page.keyboard.press('ArrowRight')
  await expect(mode).toContainText('Étape 1 / 3')
  await expect(mode.locator('.cookstep')).toHaveText('Rincer le riz')
  if (info.project.name.startsWith('mobile')) {
    const body = mode.locator('.cooking')
    // A right-to-left swipe, built in the page (Playwright cannot serialise Touch objects).
    await body.evaluate((el) => {
      const r = el.getBoundingClientRect()
      const at = (x: number) => new Touch({ identifier: 0, target: el, clientX: x, clientY: r.top + r.height / 2 })
      el.dispatchEvent(new TouchEvent('touchstart', { touches: [at(r.right - 20)], bubbles: true }))
      el.dispatchEvent(new TouchEvent('touchend', { changedTouches: [at(r.left + 20)], bubbles: true }))
    })
  } else {
    await mode.getByRole('button', { name: 'Suivante' }).click()
  }
  await expect(mode).toContainText('Étape 2 / 3')
  await expect(mode.locator('.qtyrow')).toHaveText([`Riz ${id}400 g`])
  await page.screenshot({ path: info.outputPath('cooking-step.png') })

  // Leave with Escape and come back: same step, ingredient still checked.
  await page.keyboard.press('Escape')
  await expect(mode).toHaveCount(0)
  await detail.getByRole('button', { name: 'Cuisiner pas à pas' }).click()
  await expect(mode).toContainText('Étape 2 / 3')
  await page.keyboard.press('ArrowLeft')
  await page.keyboard.press('ArrowLeft')
  await expect(mode.getByRole('checkbox')).toBeChecked()

  for (let n = 0; n < 3; n++) await page.keyboard.press('ArrowRight')
  await mode.getByRole('button', { name: 'Terminé' }).click()
  await expect(mode).toContainText("C'est prêt !")
  await page.screenshot({ path: info.outputPath('cooking-done.png') })
  // A failed cook says so inside the cooking mode, which stays open.
  await page.route('**/api/recipes/*/cook', (r) => r.fulfill({ status: 500, contentType: 'application/json', body: '{"error":"panne simulée"}' }))
  await mode.getByRole('button', { name: 'Je cuisine 4 portions' }).click()
  await expect(mode.getByText('panne simulée')).toBeVisible()
  await page.unroute('**/api/recipes/*/cook')
  await mode.getByRole('button', { name: 'Je cuisine 4 portions' }).click()
  await expect(page.getByText(`${name} : 4 portions ajoutées`).first()).toBeVisible()
  // Cooked: the next cooking mode starts over.
  await page.locator('.recipe', { hasText: name }).click()
  await detail.getByRole('button', { name: 'Cuisiner pas à pas' }).click()
  await expect(mode).toContainText('Ingrédients')
  await expect(mode.getByRole('checkbox')).not.toBeChecked()
  expect(errors.filter((m) => !m.includes('panne simulée'))).toEqual([])
})

test('tabs: the active pill covers its label, after a reload too', async ({ page }) => {
  await login(page)
  // Measured right after a reload (fonts loading), where the old indicator went wrong.
  await page.reload()
  for (const name of ['Calendrier', 'Historique', 'Recettes', 'Jour']) {
    await page.getByRole('group', { name: 'Vue' }).getByRole('tab', { name, exact: true }).click()
    const tab = page.getByRole('group', { name: 'Vue' }).getByRole('tab', { name, exact: true })
    await expect(tab).toHaveAttribute('data-state', 'active')
    // The pill is the tab's own background, so it spans the whole label.
    // The pill is the tab's own background, in the primary colour (the old indicator was a
    // separate element positioned from measurements, which went wrong).
    // Polled: the colour fades in (transition), compared once settled.
    const colours = () =>
      tab.evaluate((el) => {
        const probe = document.createElement('span')
        probe.className = 'bg-primary'
        document.body.append(probe)
        const p = getComputedStyle(probe).backgroundColor
        probe.remove()
        return { pill: getComputedStyle(el).backgroundColor, primary: p }
      })
    await expect.poll(async () => { const c = await colours(); return c.pill === c.primary }, { message: `${name} pill` }).toBe(true)
    await expect(page.getByRole('tablist').locator('[data-slot=indicator]:visible')).toHaveCount(0)
  }
  // Inactive tabs have no pill.
  const cal = page.getByRole('tab', { name: 'Calendrier', exact: true })
  expect(await cal.evaluate((el) => getComputedStyle(el).backgroundColor)).toBe('rgba(0, 0, 0, 0)')
})

test('dishes: three on the day view, managed in the Plats tab', async ({ page }, info) => {
  await login(page)
  const id = uid()
  // Five batch dishes, so the day list has to scroll.
  for (let n = 1; n <= 5; n++) {
    const r = await page.request.post('/api/dishes', {
      data: { kind: 'batch', name: `Plat ${n} ${id}`, portions: 4, macros_for: 'portion', kcal: 400, protein: 20, carbs: 40, fat: 15 },
    })
    expect(r.ok()).toBeTruthy()
  }
  await page.reload()
  const day = page.locator('.area-week .dishes')
  await expect(day.locator('.dishrow', { hasText: `Plat 1 ${id}` })).toBeAttached()

  // Above the week chart.
  const order = await page.locator('.area-week').evaluate((el) => [...el.children].map((c) => c.classList.contains('dishes') ? 'dishes' : c.classList.contains('week') ? 'week' : '?'))
  expect(order).toEqual(['dishes', 'week'])

  // Three rows visible, the rest scrolls inside the list (not the page).
  const box = await day.locator('.dishlist').evaluate((el) => {
    const rows = [...el.querySelectorAll('.dishrow')]
    const top = el.getBoundingClientRect().top
    const bottom = el.getBoundingClientRect().bottom
    const inside = rows.filter((r) => r.getBoundingClientRect().bottom <= bottom + 1 && r.getBoundingClientRect().top >= top - 1).length
    return { rows: rows.length, inside, scrolls: el.scrollHeight > el.clientHeight }
  })
  expect(box.rows).toBeGreaterThanOrEqual(5)
  expect(box.inside).toBe(3)
  expect(box.scrolls).toBe(true)
  // Faded while there is more below; not once scrolled to the end.
  const list = day.locator('.dishlist')
  await expect(list).toHaveClass(/\bmore\b/)
  await list.evaluate((el) => el.scrollTo({ top: el.scrollHeight }))
  await expect(list).not.toHaveClass(/\bmore\b/)

  // No stock buttons on the day view; the stock is shown read-only.
  await expect(day.getByRole('button', { name: /Une portion de (moins|plus)/ })).toHaveCount(0)
  await expect(day.locator('.dishrow', { hasText: `Plat 1 ${id}` })).toContainText('4/4')
  await page.screenshot({ path: info.outputPath('day-dishes.png'), fullPage: true })

  // Looking at yesterday, then "Gérer" opens the Plats tab: stock adjustable there, dishes created there.
  await page.getByRole('button', { name: 'Jour précédent' }).click()
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Hier')
  await day.getByRole('button', { name: 'Gérer' }).click()
  await expect(page.getByRole('tab', { name: 'Plats' })).toHaveAttribute('data-state', 'active')
  const row = page.locator('.dishrow', { hasText: `Plat 1 ${id}` })
  await row.getByRole('button', { name: `Une portion de moins pour Plat 1 ${id}` }).click()
  await expect(row).toContainText('3/4')
  // The Plats tab lists everything, without the day view's scroll box.
  await expect(page.locator('.dishlist')).not.toHaveClass(/\bscroll\b/)
  await page.getByRole('button', { name: 'Nouveau', exact: true }).click()
  await expect(page.getByRole('dialog')).toBeVisible()
  await page.keyboard.press('Escape')
  await page.screenshot({ path: info.outputPath('dishes-tab.png'), fullPage: true })

  // Eating from the Plats tab is for today, not the day last viewed.
  await page.locator('.dishrow', { hasText: `Plat 2 ${id}` }).getByRole('button', { name: 'Manger' }).click()
  await expect(page.getByRole('dialog', { name: 'Ajouter un repas' })).toBeVisible()
  await page.keyboard.press('Escape')

  // Back on the day view (today), the stock change shows there too.
  await page.getByRole('tab', { name: 'Jour', exact: true }).click()
  await expect(page.getByRole('heading', { level: 1 })).toHaveText("Aujourd'hui")
  await expect(page.locator('.area-week .dishrow', { hasText: `Plat 1 ${id}` })).toContainText('3/4')
})

test('dishes: automatic deletion of the empty ones, switched on in the settings', async ({ page }, info) => {
  await login(page)
  // The account is shared: off to start with, even after a failed attempt left it on.
  expect((await page.request.put('/api/dishes/cleanup', { data: { enabled: false } })).ok()).toBeTruthy()
  const name = `Curry ${uid()}`
  const r = await page.request.post('/api/dishes', {
    data: { kind: 'batch', name, portions: 1, macros_for: 'portion', kcal: 400, protein: 20, carbs: 40, fat: 15 },
  })
  expect(r.ok()).toBeTruthy()

  // Off by default: an empty dish says nothing.
  await page.goto('/plats')
  const row = page.locator('.dishrow', { hasText: name })
  const due = row.getByTestId('deleted-in')
  await row.getByRole('button', { name: `Une portion de moins pour ${name}` }).click()
  await expect(row).toContainText('0/1')
  await expect(due).toHaveCount(0)

  await page.goto('/compte/parametres')
  const cleanup = page.getByRole('switch', { name: 'Supprimer automatiquement les plats épuisés' })
  await expect(cleanup).toBeEnabled()
  await expect(cleanup).not.toBeChecked()
  await cleanup.click()
  await expect(cleanup).toBeChecked()
  await page.reload()
  await expect(cleanup).toBeChecked()
  await page.screenshot({ path: info.outputPath('settings-cleanup.png'), fullPage: true })

  await page.goto('/plats')
  await expect(due).toHaveText(/^supprimé dans 2\sjours$/)
  await page.screenshot({ path: info.outputPath('dishes-deleted-in.png'), fullPage: true })
  // A portion put back cancels it.
  await row.getByRole('button', { name: `Une portion de plus pour ${name}` }).click()
  await expect(row).toContainText('1/1')
  await expect(due).toHaveCount(0)

  // Off again for the other tests.
  await page.goto('/compte/parametres')
  await expect(cleanup).toBeChecked()
  await cleanup.click()
  await expect(cleanup).not.toBeChecked()
})

test('urls: every view can be opened directly, back and forward follow', async ({ page }, info) => {
  await login(page)
  const vue = page.getByRole('group', { name: 'Vue' })
  const active = (name: string) => expect(vue.getByRole('tab', { name, exact: true })).toHaveAttribute('data-state', 'active')

  // Tabs change the URL; back / forward follow.
  await expect(page).toHaveURL(/\/jour$/)
  await vue.getByRole('tab', { name: 'Calendrier' }).click()
  await expect(page).toHaveURL(/\/calendrier$/)
  await vue.getByRole('tab', { name: 'Historique' }).click()
  await page.getByRole('tab', { name: '30 jours' }).click()
  await expect(page).toHaveURL(/\/historique\?periode=30$/)
  await page.goBack()
  await expect(page).toHaveURL(/\/historique$/)
  await expect(page.getByRole('tab', { name: '7 jours' })).toHaveAttribute('data-state', 'active')
  await page.goBack()
  await active('Calendrier')
  await page.goForward()
  await active('Historique')

  // Direct openings, after a reload too.
  await page.goto('/calendrier/2026-03')
  await active('Calendrier')
  await expect(page.getByText('Mars 2026')).toBeVisible()
  await page.getByRole('button', { name: 'Mois précédent' }).click()
  await expect(page).toHaveURL(/\/calendrier\/2026-02$/)
  await page.reload()
  await expect(page.getByText('Février 2026')).toBeVisible()
  await expect(page).toHaveTitle('Calendrier · Pantrium')

  await page.goto('/historique?periode=30')
  await expect(page.getByRole('tab', { name: '30 jours' })).toHaveAttribute('data-state', 'active')
  await page.goto('/plats')
  await active('Plats')
  // The former ingredients sub-tab leads to the recipes; my foods have their own page.
  await page.goto('/recettes/ingredients')
  await expect(page).toHaveURL(/\/recettes$/)
  await active('Recettes')
  await page.goto('/aliments')
  await expect(page.getByRole('heading', { name: 'Mes aliments' })).toBeVisible()
  await expect(page).toHaveTitle('Mes aliments · Pantrium')

  // A day: arrows change the URL, today has none.
  await page.goto('/jour')
  await page.getByRole('button', { name: 'Jour précédent' }).click()
  await expect(page).toHaveURL(/\/jour\/\d{4}-\d{2}-\d{2}$/)
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Hier')
  await page.reload()
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Hier')
  // Back while adding a meal closes the form: the meal cannot land on another day.
  const yesterday = page.url()
  await page.getByRole('button', { name: 'Ajouter un repas' }).click()
  await expect(page.getByRole('dialog', { name: 'Ajouter un repas' })).toBeVisible()
  await page.goBack()
  await expect(page.getByRole('dialog', { name: 'Ajouter un repas' })).toBeHidden()
  await expect(page).toHaveURL(yesterday)
  await page.getByRole('button', { name: 'Jour suivant' }).click()
  await expect(page).toHaveURL(/\/jour$/)

  // A recipe card: open directly, back closes it, the title names it.
  const id = uid()
  const name = `Lien ${id}`
  const recipe = await (await page.request.post('/api/recipes', { data: { name, portions: 2, items: [] } })).json()
  await page.goto(`/recettes/${recipe.id}`)
  const sheet = page.getByRole('dialog', { name })
  await expect(sheet).toBeVisible()
  await expect(page).toHaveTitle(`${name} · Recettes · Pantrium`)
  await page.screenshot({ path: info.outputPath('url-recipe.png') })
  await page.goto('/plats')
  await page.goto('/recettes')
  await page.locator('.recipe', { hasText: name }).click()
  await expect(page).toHaveURL(new RegExp(`/recettes/${recipe.id}$`))
  await page.goBack()
  await expect(sheet).toBeHidden()
  await expect(page).toHaveURL(/\/recettes$/)
  // Closing with the button goes back too: "back" then leaves Recettes rather than reopening it.
  await page.locator('.recipe', { hasText: name }).click()
  await sheet.getByRole('button', { name: 'Fermer' }).click()
  await expect(sheet).toBeHidden()
  await expect(page).toHaveURL(/\/recettes$/)
  await page.goBack()
  await expect(page).toHaveURL(/\/plats$/)

  // Back with an editor open closes the editor and stays put (nothing typed is lost elsewhere).
  // (In-app navigation: a back across a full page load reloads the page, out of the router's hands.)
  await vue.getByRole('tab', { name: 'Recettes' }).click()
  await expect(page).toHaveURL(/\/recettes$/)
  await page.getByRole('button', { name: 'Nouvelle', exact: true }).click()
  const editor = page.getByRole('dialog', { name: 'Nouvelle recette' })
  await expect(editor).toBeVisible()
  await page.goBack()
  await expect(editor).toBeHidden()
  await expect(page).toHaveURL(/\/recettes$/)

  // Invalid or inaccessible URLs land on the parent view, without an error.
  await page.request.delete(`/api/recipes/${recipe.id}`)
  for (const [url, parent] of [
    [`/recettes/${recipe.id}`, /\/recettes$/],
    ['/recettes/pas-un-id', /\/recettes$/],
    ['/calendrier/2026-13', /\/calendrier$/],
    ['/jour/2026-02-30', /\/jour$/],
    ['/jour/2999-01-01', /\/jour$/],
    ['/nimporte/quoi', /\/jour$/],
  ] as const) {
    await page.goto(url)
    await expect(page, url).toHaveURL(parent)
    await expect(page.getByRole('alert'), url).toHaveCount(0)
  }
})

test('urls: a page opened logged out comes back after login', async ({ page }) => {
  await page.goto('/historique?periode=30')
  await page.getByLabel('Adresse e-mail', { exact: true }).fill(user)
  await page.getByLabel('Mot de passe', { exact: true }).fill(password)
  await page.getByRole('button', { name: 'Se connecter' }).click()
  await expect(page.getByRole('tab', { name: '30 jours' })).toHaveAttribute('data-state', 'active')
  await expect(page).toHaveURL(/\/historique\?periode=30$/)
})

test('onboarding: questionnaire, explained proposal, compared and saved', async ({ page }, info) => {
  await login(page)
  const before = await (await page.request.get('/api/goals')).json()
  const profile = await (await page.request.get('/api/profile')).json()
  // Offered on the day view while never answered nor put off (on a fresh test database, the
  // first project's run; later runs find it answered).
  if (!profile.answers && !profile.dismissed) {
    await expect(page.getByText('Calcule tes objectifs')).toBeVisible()
  }
  await page.goto('/objectifs/questionnaire')
  await expect(page).toHaveTitle('Questionnaire · Pantrium')

  // Missing answers are pointed out (the form may be prefilled by an earlier pass).
  await page.getByLabel('Année de naissance').fill('')
  await page.getByRole('button', { name: 'Suivant' }).click()
  await expect(page.getByText('Indique ton année de naissance.')).toBeVisible()
  await page.getByText('Homme', { exact: true }).click()
  // 35 years old whatever the year the suite runs (the expected numbers depend on the age).
  const born = String(new Date().getFullYear() - 35)
  await page.getByLabel('Année de naissance').fill(born)
  await page.getByLabel('Taille (cm)').fill('178')
  await page.getByLabel('Poids (kg)').fill('80')
  await page.getByRole('button', { name: 'Suivant' }).click()
  await page.getByText('Je ne sais pas', { exact: true }).click()
  await page.getByRole('button', { name: 'Suivant' }).click()
  await page.getByText('Manuel lourd', { exact: true }).click()
  await page.getByText('Un peu chaque jour', { exact: true }).click()
  await page.getByRole('button', { name: 'Suivant' }).click()
  await page.getByText('Je note mes séances', { exact: true }).click()
  await page.getByRole('button', { name: 'Suivant' }).click()
  await page.getByText('Perdre du poids', { exact: true }).click()
  await page.getByText('0,5 kg / semaine', { exact: true }).click()
  await page.getByRole('button', { name: 'Suivant' }).click()
  await page.getByRole('button', { name: 'Voir le résultat' }).click()

  // Construction worker, 35 y, 178 cm, 80 kg, losing 0.5 kg/week (reference profile of #119):
  // 1743 × 2.05 = 3572, −550 → 3000 kcal; protein 1.8 g/kg on 80 kg.
  await expect(page.getByText('3 000 kcal', { exact: true })).toBeVisible()
  await expect(page.locator('.calc')).toContainText('× 2,05')
  await expect(page.locator('.calc')).toContainText('3 572 kcal')
  await expect(page.locator('.calc')).toContainText('Mifflin-St Jeor')
  // Personal adjustment recomputes: −10 % → 3215 maintenance.
  await page.getByRole('button', { name: 'Je dépense moins' }).click()
  await page.getByRole('button', { name: 'Je dépense moins' }).click()
  await expect(page.locator('.calc')).toContainText('-10 %')
  await expect(page.locator('.calc')).toContainText('3 215 kcal')
  await page.screenshot({ path: info.outputPath('onboarding-result.png'), fullPage: true })
  // Back to 0 (a later pass starts from the saved answers).
  await page.getByRole('button', { name: 'Je dépense plus' }).click()
  await page.getByRole('button', { name: 'Je dépense plus' }).click()
  await expect(page.getByText('3 000 kcal', { exact: true })).toBeVisible()

  // Compared with the current goals; kept as they were (edited back) so other tests are unaffected.
  const grouped = (n: number) => new RegExp(String(Math.round(n)).replace(/\B(?=(\d{3})+$)/g, '\\s?') + ' kcal')
  await expect(page.locator('.goalcmp')).toContainText(grouped(before.kcal))
  for (const [label, v] of [['Calories', before.kcal], ['Protéines', before.protein], ['Glucides', before.carbs], ['Lipides', before.fat]] as const) {
    await page.getByLabel(`${label}, nouvel objectif`).fill(String(v))
  }
  await page.getByRole('button', { name: 'Enregistrer' }).click()
  await expect(page).toHaveURL(/\/jour$/)
  await expect(page.getByText('Calcule tes objectifs')).toHaveCount(0)
  const after = await (await page.request.get('/api/goals')).json()
  expect([after.kcal, after.protein, after.carbs, after.fat, after.weight_kg, after.sport_in_goal]).toEqual([before.kcal, before.protein, before.carbs, before.fat, 80, false])

  // A new pass is prefilled.
  await page.goto('/objectifs/questionnaire')
  await expect(page.getByRole('heading', { name: 'Refaire le questionnaire' })).toBeVisible()
  await expect(page.getByLabel('Année de naissance')).toHaveValue(born)
  await page.getByRole('button', { name: 'Annuler' }).click()
  await expect(page).toHaveURL(/\/jour$/)
  // Leave the weight as it was for any later test.
  await page.request.patch('/api/goals', { data: { weight_kg: before.weight_kg } })
})

test('weights: weigh-in from the day view, trend chart and real expenditure in History', async ({ page }, info) => {
  await login(page)
  await page.getByRole('button', { name: 'Noter mon poids' }).click()
  const sheet = page.getByRole('dialog', { name: 'Noter mon poids' })
  await sheet.getByLabel('Poids (kg)').fill('81.4')
  await sheet.getByLabel('Note').fill('le matin')
  await sheet.getByRole('button', { name: 'Enregistrer' }).click()
  await expect(sheet).toBeHidden()

  // Three weeks of weigh-ins (idempotent: one per day), counted back from the server's today
  // (the day of the weigh-in just saved: no browser time zone involved).
  const before = await (await page.request.get('/api/goals')).json()
  const list = await (await page.request.get('/api/weights?from=2000-01-01&to=2100-01-01')).json()
  const today = list.at(-1).day as string
  expect(list.at(-1).kg).toBe(81.4)
  const base = new Date(`${today}T12:00:00Z`).getTime()
  for (let n = 1; n <= 20; n++) {
    const day = new Date(base - n * 86400000).toISOString().slice(0, 10)
    expect((await page.request.post('/api/weights', { data: { day, kg: 81.4 + n * 0.07 + (n % 2 ? 0.4 : -0.4) } })).ok()).toBeTruthy()
  }

  await page.goto('/historique?periode=30')
  const chart = page.locator('figure', { hasText: 'Poids' })
  await expect(chart.locator('circle')).toHaveCount(21)
  await expect(chart.locator('.wtrend')).toHaveAttribute('d', /^M.+L/)
  // Today's weigh-in, with its note, reachable by keyboard.
  await chart.locator('.hit').last().focus()
  await expect(chart.locator('.tooltip')).toContainText('81,4 kg')
  await expect(chart.locator('.tooltip')).toContainText('le matin')
  // Real expenditure: meals are logged on a few days only in the test data, so it says so (the
  // computation itself is covered by the API test).
  const card = page.locator('.expenditure')
  await expect(card).toContainText('Dépense réelle')
  await expect(card).toContainText(/Repas notés \d+ jours? sur 21 : il en faut au moins 15/)
  await page.screenshot({ path: info.outputPath('weights.png'), fullPage: true })
  // Leave the goals' weight as it was for later tests.
  await page.request.patch('/api/goals', { data: { weight_kg: before.weight_kg } })
})

test('measurements: log, complete the day, change over the period, edit and delete', async ({ page }, info) => {
  await login(page)
  // Start from no entry (the database is shared by the tests of a run).
  for (const e of await (await page.request.get('/api/measurements?from=2000-01-01&to=2100-01-01')).json())
    await page.request.delete(`/api/measurements/${e.day}`)
  await page.goto('/historique?periode=30')
  const card = page.getByTestId('measurements')
  await expect(card).toContainText('Aucun relevé sur la période')

  await card.getByRole('button', { name: 'Noter mes mensurations' }).click()
  let sheet = page.getByRole('dialog', { name: 'Noter mes mensurations' })
  await sheet.getByLabel('Tour de taille').fill('90,5')
  await sheet.getByLabel('Note').fill('le matin, à jeun')
  await sheet.getByRole('button', { name: 'Enregistrer' }).click()
  await expect(sheet).toBeHidden()
  await expect(card).toContainText('Tour de taille : 90,5 cm')

  // An older entry: the change over the period shows, with a chart.
  const today = (await (await page.request.get('/api/measurements?from=2000-01-01&to=2100-01-01')).json())[0].day as string
  const earlier = new Date(new Date(`${today}T12:00:00Z`).getTime() - 10 * 86400000).toISOString().slice(0, 10)
  expect((await page.request.post('/api/measurements', { data: { day: earlier, waist: 92, hips: 103 } })).ok()).toBeTruthy()
  await page.reload()
  await expect(card.getByTestId('measure-change')).toContainText('Tour de taille : −1,5 cm')
  await expect(card.locator('.wtrend')).toHaveAttribute('d', /^M.+L/)

  // Logging today again completes today's entry: the previous one shows as a reference.
  await card.getByRole('button', { name: 'Noter mes mensurations' }).click()
  sheet = page.getByRole('dialog', { name: 'Modifier mes mensurations' })
  await expect(sheet.getByLabel('Tour de taille')).toHaveValue('90,5')
  await expect(sheet.getByLabel('Hanches')).toHaveAttribute('placeholder', '103')
  await sheet.getByLabel('Hanches').fill('101,2')
  await sheet.getByRole('button', { name: 'Enregistrer' }).click()
  await expect(sheet).toBeHidden()
  await expect(card).toContainText('Tour de taille 90,5 · Hanches 101,2')
  await card.getByRole('combobox', { name: 'Mesure affichée' }).click()
  await page.getByRole('option', { name: 'Hanches' }).click()
  await expect(card.getByTestId('measure-change')).toContainText('Hanches : −1,8 cm')
  await page.screenshot({ path: info.outputPath('measurements.png'), fullPage: true })

  // Out of range, then every value cleared: refused with a message.
  await card.getByRole('button', { name: /Modifier le relevé du/ }).first().click()
  sheet = page.getByRole('dialog', { name: 'Modifier mes mensurations' })
  await sheet.getByLabel('Tour de taille').fill('9')
  await sheet.getByRole('button', { name: 'Enregistrer' }).click()
  await expect(sheet).toContainText('Tour de taille : entre 10 et 300 cm.')
  await sheet.getByLabel('Tour de taille').fill('')
  await sheet.getByLabel('Hanches').fill('')
  await sheet.getByRole('button', { name: 'Enregistrer' }).click()
  await expect(sheet).toContainText('Indique au moins une mesure')
  await page.screenshot({ path: info.outputPath('measurements-sheet.png') })
  // Delete it (two clicks): the older entry remains.
  await sheet.getByRole('button', { name: 'Supprimer' }).click()
  await sheet.getByRole('button', { name: 'Confirmer' }).click()
  await expect(sheet).toBeHidden()
  await expect(card.getByRole('button', { name: /Modifier le relevé du/ })).toHaveCount(1)
  await page.request.delete(`/api/measurements/${earlier}`)
})

test('body fat: logged with the measurements, offered in the profile, saved only on click', async ({ page }, info) => {
  await login(page)
  for (const e of await (await page.request.get('/api/measurements?from=2000-01-01&to=2100-01-01')).json())
    await page.request.delete(`/api/measurements/${e.day}`)
  await page.goto('/historique?periode=30')
  const card = page.getByTestId('measurements')
  await card.getByRole('button', { name: 'Noter mes mensurations' }).click()
  let sheet = page.getByRole('dialog', { name: 'Noter mes mensurations' })
  await sheet.getByLabel('Masse grasse (%)').fill('71')
  await sheet.getByRole('button', { name: 'Enregistrer' }).click()
  await expect(sheet).toContainText('Masse grasse : entre 3 et 70 %.')
  await sheet.getByLabel('Masse grasse (%)').fill('21,4')
  await sheet.getByRole('button', { name: 'Enregistrer' }).click()
  await expect(sheet).toBeHidden()
  await expect(card).toContainText('Masse grasse 21,4 %')

  // An older reading: the change is in points.
  const today = (await (await page.request.get('/api/measurements?from=2000-01-01&to=2100-01-01')).json())[0].day as string
  const earlier = new Date(new Date(`${today}T12:00:00Z`).getTime() - 7 * 86400000).toISOString().slice(0, 10)
  expect((await page.request.post('/api/measurements', { data: { day: earlier, body_fat_pct: 22.6 } })).ok()).toBeTruthy()
  await page.reload()
  await expect(card.getByTestId('measure-change')).toContainText('Masse grasse : −1,2 point')
  await page.screenshot({ path: info.outputPath('body-fat.png'), fullPage: true })

  // The profile offers it; "Utiliser" only fills the field.
  // Answers saved first (the card shows the form only once the questionnaire is filled).
  let profile = await (await page.request.get('/api/profile')).json()
  if (!profile.answers) {
    const answers = { sex: 'male', birth_year: 1990, height_cm: 178, weight_kg: 80, body: 'unknown', work: 'seated', walking: 'medium', logs_sport: true, aim: 'maintain' }
    expect((await page.request.put('/api/profile/answers', { data: { answers } })).ok()).toBeTruthy()
    profile = await (await page.request.get('/api/profile')).json()
  }
  expect(profile.answers.body_fat_pct ?? null).not.toBe(21.4)
  await page.goto('/compte/profil')
  const offer = page.getByTestId('measured-fat')
  await expect(offer).toContainText('Dernière mesure : 21,4 %')
  const writes: string[] = []
  page.on('request', (r) => r.method() !== 'GET' && r.url().includes('/api/profile') && writes.push(r.url()))
  await offer.getByRole('button', { name: 'Utiliser' }).click()
  await expect(page.getByLabel('Masse grasse (%)')).toHaveValue('21.4')
  await page.waitForTimeout(500)
  expect(writes).toEqual([])
  await page.screenshot({ path: info.outputPath('body-fat-profile.png'), fullPage: true })
  // Nothing saved without the click on Enregistrer.
  expect((await (await page.request.get('/api/profile')).json()).answers).toEqual(profile.answers)
  for (const d of [today, earlier]) await page.request.delete(`/api/measurements/${d}`)
})

test('goals recomputed from the trends: proposed in History, put off, applied', async ({ page }, info) => {
  await login(page)
  const goalsBefore = await (await page.request.get('/api/goals')).json()
  const profileBefore = await (await page.request.get('/api/profile')).json()
  // Answers at 95 kg; weighing 80 kg today and the day before (trend 80 kg).
  const answers = { sex: 'male', birth_year: 1990, height_cm: 178, weight_kg: 95, body: 'unknown', work: 'seated', walking: 'medium', logs_sport: true, aim: 'maintain' }
  const est = await (await page.request.post('/api/profile/estimate', { data: answers })).json()
  expect((await page.request.post('/api/profile/apply', { data: { answers, kcal: est.kcal, protein: est.protein, carbs: est.carbs, fat: est.fat } })).ok()).toBeTruthy()
  for (const e of await (await page.request.get('/api/weights?from=2000-01-01&to=2100-01-01')).json())
    await page.request.delete(`/api/weights/${e.day}`)
  const today = (await (await page.request.post('/api/weights', { data: { kg: 80 } })).json()).day as string

  await page.goto('/historique')
  const alert = page.getByTestId('goal-update')
  await expect(alert).toContainText('Objectifs recalculés avec ton poids (80 kg)')
  // Put off: hidden for the session; the goals are unchanged.
  await alert.getByRole('button', { name: 'Plus tard' }).click()
  await expect(alert).toBeHidden()
  expect((await (await page.request.get('/api/goals')).json()).kcal).toBe(est.kcal)
  await page.reload()
  await expect(alert).toBeVisible()
  await page.screenshot({ path: info.outputPath('goal-update.png'), fullPage: true })
  await alert.getByRole('button', { name: 'Appliquer' }).click()
  await expect(page.getByText(/Objectif ajusté : [\d\s\u202f]+ kcal/).first()).toBeVisible()
  await expect(alert).toBeHidden()
  const after = await (await page.request.get('/api/goals')).json()
  expect(after.kcal).toBeLessThan(est.kcal - 49)
  expect((await (await page.request.get('/api/profile')).json()).answers.weight_kg).toBe(80)

  // Leave things as they were for later tests.
  await page.request.delete(`/api/weights/${today}`)
  if (profileBefore.answers) {
    await page.request.post('/api/profile/apply', { data: { answers: profileBefore.answers, kcal: goalsBefore.kcal, protein: goalsBefore.protein, carbs: goalsBefore.carbs, fat: goalsBefore.fat } })
  }
  await page.request.patch('/api/goals', { data: { kcal: goalsBefore.kcal, protein: goalsBefore.protein, carbs: goalsBefore.carbs, fat: goalsBefore.fat, weight_kg: goalsBefore.weight_kg } })
})

test('real expenditure: the proposed adjustment is applied on click', async ({ page }) => {
  await login(page)
  const goalsBefore = await (await page.request.get('/api/goals')).json()
  const profileBefore = await (await page.request.get('/api/profile')).json()
  const answers = { sex: 'male', birth_year: 1990, height_cm: 178, weight_kg: 80, body: 'unknown', work: 'seated', walking: 'medium', logs_sport: true, aim: 'maintain', adjust_pct: 0 }
  const est = await (await page.request.post('/api/profile/estimate', { data: answers })).json()
  expect((await page.request.post('/api/profile/apply', { data: { answers, kcal: est.kcal, protein: est.protein, carbs: est.carbs, fat: est.fat } })).ok()).toBeTruthy()
  for (const e of await (await page.request.get('/api/weights?from=2000-01-01&to=2100-01-01')).json())
    await page.request.delete(`/api/weights/${e.day}`)
  // 21 days at a steady 80 kg eating far more than the estimate: a +5 % step is proposed.
  const today = (await (await page.request.post('/api/weights', { data: { kg: 80 } })).json()).day as string
  const base = new Date(`${today}T12:00:00Z`).getTime()
  const meals: string[] = []
  for (let n = 0; n <= 20; n++) {
    const day = new Date(base - n * 86400000).toISOString().slice(0, 10)
    await page.request.post('/api/weights', { data: { day, kg: 80 } })
    const m = await (await page.request.post('/api/meals', { data: { day, slot: 'lunch', name: 'Test', kcal: 3600, protein: 150, carbs: 400, fat: 120 } })).json()
    meals.push(m.id)
  }
  await page.goto('/historique')
  const card = page.locator('.expenditure')
  await card.getByRole('button', { name: 'Appliquer' }).click()
  await expect(page.getByText(/Objectif ajusté : [\d\s\u202f]+ kcal/).first()).toBeVisible()
  expect((await (await page.request.get('/api/profile')).json()).answers.adjust_pct).toBe(5)

  for (const id of meals) await page.request.delete(`/api/meals/${id}`)
  for (let n = 0; n <= 20; n++) await page.request.delete(`/api/weights/${new Date(base - n * 86400000).toISOString().slice(0, 10)}`)
  if (profileBefore.answers) await page.request.post('/api/profile/apply', { data: { answers: profileBefore.answers, kcal: goalsBefore.kcal, protein: goalsBefore.protein, carbs: goalsBefore.carbs, fat: goalsBefore.fat } })
  await page.request.patch('/api/goals', { data: { kcal: goalsBefore.kcal, protein: goalsBefore.protein, carbs: goalsBefore.carbs, fat: goalsBefore.fat, weight_kg: goalsBefore.weight_kg } })
})

test('automatic adjustment: switched on in the profile, told on the day view, undone', async ({ page }, info) => {
  // Desktop only: it signs up a new account (no adjustment yet, one every 7 days at most) and
  // signups are limited to 5 per hour; the phone layout is checked below with a phone viewport.
  test.skip(info.project.name !== 'desktop', 'one signup per run')
  await page.goto('/')
  const email = `auto-${uid()}@exemple.fr`
  expect((await page.request.post('/api/auth/signup', { data: { email, password: 'rhubarbe violette 2026 !' } })).ok()).toBeTruthy()
  const answers = { sex: 'male', birth_year: 1990, height_cm: 178, weight_kg: 95, body: 'unknown', work: 'seated', walking: 'medium', logs_sport: true, aim: 'maintain' }
  const est = await (await page.request.post('/api/profile/estimate', { data: answers })).json()
  expect((await page.request.post('/api/profile/apply', { data: { answers, kcal: est.kcal, protein: est.protein, carbs: est.carbs, fat: est.fat } })).ok()).toBeTruthy()
  expect((await page.request.post('/api/weights', { data: { kg: 80 } })).ok()).toBeTruthy()

  await page.goto('/compte/profil')
  const toggle = page.getByRole('switch', { name: 'Ajuster mes objectifs automatiquement' })
  await expect(toggle).not.toBeChecked()
  await toggle.click()
  await expect(toggle).toBeChecked()
  expect((await (await page.request.get('/api/goals')).json()).auto_adjust).toBe(true)
  await page.screenshot({ path: info.outputPath('auto-adjust-profile.png'), fullPage: true })

  await page.goto('/jour')
  const alert = page.getByTestId('goals-adjusted')
  await expect(alert).toContainText('Objectifs ajustés')
  await expect(alert).toContainText('poids 80 kg')
  const adjusted = (await (await page.request.get('/api/goals')).json()).kcal
  expect(adjusted).toBeLessThan(est.kcal - 49)
  await page.screenshot({ path: info.outputPath('auto-adjust-day.png'), fullPage: true })
  await page.setViewportSize({ width: 390, height: 844 })
  await page.emulateMedia({ colorScheme: 'dark' })
  await page.screenshot({ path: info.outputPath('auto-adjust-day-phone-dark.png'), fullPage: true })
  await page.setViewportSize({ width: 1280, height: 800 })
  await alert.getByRole('button', { name: 'Annuler' }).click()
  await expect(alert).toBeHidden()
  expect((await (await page.request.get('/api/goals')).json()).kcal).toBe(est.kcal)
  // Not applied again right away.
  await page.reload()
  await expect(page.getByRole('heading', { name: "Aujourd'hui" })).toBeVisible()
  await expect(alert).toBeHidden()
})

test('signup: from the login page to the day view, with the questionnaire offered', async ({ page }, info) => {
  await page.goto('/')
  await page.getByRole('link', { name: 'Créer un compte' }).click()
  await expect(page).toHaveURL(/\/inscription$/)
  const email = `nouveau-${uid()}@exemple.fr`
  await page.getByLabel('Adresse e-mail', { exact: true }).fill(email)
  await page.getByLabel('Prénom').fill('Marie')
  // A guessable password is refused by the server, with its message.
  await page.getByLabel('Mot de passe', { exact: true }).fill('qwertyuiop')
  await page.getByLabel('Confirmation', { exact: true }).fill('qwertyuiop')
  await page.getByRole('button', { name: 'Créer mon compte' }).click()
  await expect(page.getByText('facile à deviner')).toBeVisible()
  await page.screenshot({ path: info.outputPath('signup.png'), fullPage: true })

  await page.getByLabel('Mot de passe', { exact: true }).fill('une phrase assez longue')
  await page.getByLabel('Confirmation', { exact: true }).fill('une phrase assez longue')
  await page.getByRole('button', { name: 'Créer mon compte' }).click()
  await expect(page).toHaveURL(/\/jour$/)
  await expect(page.getByText('Calcule tes objectifs')).toBeVisible()
  // A logged-in user does not see the signup page.
  await page.goto('/inscription')
  await expect(page).toHaveURL(/\/jour$/)
})

test('account: profile and settings pages, from the menu and by URL', async ({ page }, info) => {
  await login(page)
  // The menu only links to the pages, keeps the theme and logging out.
  await page.getByRole('button', { name: 'Menu du compte' }).click()
  const menu = page.getByRole('dialog')
  await expect(menu.getByText(user)).toBeVisible()
  await expect(menu.getByRole('button', { name: 'Objectifs journaliers' })).toHaveCount(0)
  await expect(menu.getByText('Connexion MCP')).toHaveCount(0)
  await menu.getByRole('button', { name: 'Profil' }).click()
  await expect(menu).toBeHidden()
  await expect(page).toHaveURL(/\/compte\/profil$/)
  await expect(page).toHaveTitle('Profil · Pantrium')
  await expect(page.getByRole('heading', { name: 'Objectifs' })).toBeVisible()
  // The goals are loaded (2 200 kcal by default, or whatever an earlier test saved).
  await expect(page.locator('dd').filter({ hasText: /^\d[\d\s\u202f]* kcal$/ })).toBeVisible()
  // No main tab is active on the account pages; the sub-tab follows the URL.
  await expect(page.getByRole('tab', { name: 'Jour', exact: true })).toHaveAttribute('data-state', 'inactive')
  const subs = page.getByRole('group', { name: 'Profil ou paramètres' })
  await expect(subs.getByRole('tab', { name: 'Profil' })).toHaveAttribute('data-state', 'active')
  await page.waitForTimeout(400) // let the pill transitions finish before the screenshot
  await page.screenshot({ path: info.outputPath('profile.png'), fullPage: true })

  await page.getByRole('button', { name: 'Menu du compte' }).click()
  await page.getByRole('dialog').getByRole('button', { name: 'Paramètres' }).click()
  await expect(page).toHaveURL(/\/compte\/parametres$/)
  await expect(page).toHaveTitle('Paramètres · Pantrium')
  await expect(page.getByRole('heading', { name: 'Connexion MCP' })).toBeVisible()
  await expect(page.getByTestId('mcp-url')).toBeVisible()
  await expect(subs.getByRole('tab', { name: 'Paramètres' })).toHaveAttribute('data-state', 'active')
  await expect(subs.getByRole('tab', { name: 'Profil' })).toHaveAttribute('data-state', 'inactive')
  await page.waitForTimeout(400)
  await page.screenshot({ path: info.outputPath('settings.png'), fullPage: true })
  await expect.poll(() => page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth)).toBeLessThanOrEqual(0)

  // Back returns to the profile; direct openings and reloads work; unknown pages fall back.
  await page.goBack()
  await expect(page).toHaveURL(/\/compte\/profil$/)
  await page.goto('/compte/parametres')
  await expect(page.getByRole('heading', { name: 'Connexion MCP' })).toBeVisible()
  await page.goto('/compte/nimporte')
  await expect(page).toHaveURL(/\/compte\/profil$/)
  await page.goto('/compte')
  await expect(page).toHaveURL(/\/compte\/profil$/)
})

test('account: a page opened logged out comes back after login', async ({ page }) => {
  await page.goto('/compte/parametres')
  await page.getByLabel('Adresse e-mail', { exact: true }).fill(user)
  await page.getByLabel('Mot de passe', { exact: true }).fill(password)
  await page.getByRole('button', { name: 'Se connecter' }).click()
  await expect(page.getByRole('heading', { name: 'Connexion MCP' })).toBeVisible()
  await expect(page).toHaveURL(/\/compte\/parametres$/)
})

test('settings: create a token, copy the examples, rename it, revoke it', async ({ page }, info) => {
  await login(page)
  await page.goto('/compte/parametres')
  const name = `Agent ${uid()}`
  const field = page.getByLabel('Nom du token')
  await field.fill(name)
  await page.getByRole('button', { name: 'Créer un token' }).click()
  const shown = page.getByText(/^pnt_/)
  await expect(shown).toBeVisible()
  const secret = (await shown.textContent())!.trim()
  const mcp = () =>
    page.request.post('/mcp', {
      headers: { authorization: `Bearer ${secret}`, accept: 'application/json, text/event-stream', 'content-type': 'application/json' },
      data: { jsonrpc: '2.0', id: 1, method: 'initialize', params: { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'e2e', version: '0' } } },
    })
  expect((await mcp()).status()).toBe(200)

  // The examples carry the real URL and, right after the creation, the real token.
  const url = await page.getByTestId('mcp-url').textContent()
  expect(url).toMatch(/\/mcp$/)
  for (const id of ['config-claude-code', 'config-json']) {
    const text = await page.getByTestId(id).textContent()
    expect(text).toContain(url!)
    expect(text).toContain(`Bearer ${secret}`)
  }
  await page.getByRole('button', { name: 'Copier le token' }).click()
  await expect(page.getByText('Token copié', { exact: true })).toBeVisible()
  await page.screenshot({ path: info.outputPath('settings-token.png'), fullPage: true })

  // Rename it: the token keeps working.
  const renamed = `${name} bis`
  await page.getByRole('button', { name: `Renommer ${name}` }).click()
  await page.getByLabel('Nouveau nom du token').fill(renamed)
  await page.getByRole('button', { name: 'OK', exact: true }).click()
  await expect(page.getByText(renamed, { exact: true })).toBeVisible()
  expect((await mcp()).status()).toBe(200)
  // After a reload the secret is gone from the examples.
  await page.reload()
  await expect(page.getByTestId('config-json')).toContainText('Bearer <token>')

  // The token's row: its name and its button (Révoquer, then Confirmer).
  const row = page.getByTestId('token-row').filter({ has: page.getByText(renamed, { exact: true }) })
  await expect(row).toHaveCount(1)
  await row.getByRole('button', { name: 'Révoquer' }).click()
  await row.getByRole('button', { name: 'Confirmer' }).click()
  await expect(page.getByText(renamed, { exact: true })).toHaveCount(0)
  expect((await mcp()).status()).toBe(401)
})

test('profile: names, measurements with a proposed recalculation, password', async ({ page }, info) => {
  // A fresh account, so the password change does not affect the other tests.
  const email = `profil-${uid()}@exemple.fr`
  const first = 'une phrase assez longue'
  await page.goto('/inscription')
  await page.getByLabel('Adresse e-mail', { exact: true }).fill(email)
  await page.getByLabel('Mot de passe', { exact: true }).fill(first)
  await page.getByLabel('Confirmation', { exact: true }).fill(first)
  await page.getByRole('button', { name: 'Créer mon compte' }).click()
  await expect(page).toHaveURL(/\/jour$/)

  await page.goto('/compte/profil')
  // No questionnaire yet: invited to fill it.
  await expect(page.getByRole('link', { name: 'Remplir le questionnaire' })).toBeVisible()

  // Names: shown in the menu instead of the address.
  await page.getByLabel('Prénom').fill('Marie')
  await page.getByLabel('Nom', { exact: true }).fill('Durand')
  await page.getByRole('heading', { name: 'Identité' }).locator('..').locator('..').getByRole('button', { name: 'Enregistrer' }).click()
  await expect(page.getByText('Nom enregistré', { exact: true })).toBeVisible()
  await page.getByRole('button', { name: 'Menu du compte' }).click()
  await expect(page.getByRole('dialog').getByRole('heading', { name: 'Marie Durand' })).toBeVisible()
  await page.keyboard.press('Escape')

  // Measurements: answers saved through the API (as after the questionnaire), then edited here.
  const answers = { sex: 'female', birth_year: 1990, height_cm: 165, weight_kg: 60, body: 'unknown', work: 'seated', walking: 'medium', logs_sport: true, aim: 'maintain' }
  expect((await page.request.put('/api/profile/answers', { data: { answers } })).status()).toBe(200)
  const before = await (await page.request.get('/api/goals')).json()
  await page.reload()
  await page.getByLabel('Taille (cm)').fill('180')
  await page.getByRole('heading', { name: 'Morphologie' }).locator('..').locator('..').getByRole('button', { name: 'Enregistrer' }).click()
  const proposal = page.getByTestId('proposal')
  await expect(proposal.getByText('Objectifs recalculés')).toBeVisible()
  // Saving the measurements did not change the goals.
  expect(await (await page.request.get('/api/goals')).json()).toEqual(before)
  await page.screenshot({ path: info.outputPath('profile.png'), fullPage: true })
  await proposal.getByRole('button', { name: 'Appliquer' }).click()
  await expect(page.getByText('Objectifs mis à jour', { exact: true })).toBeVisible()
  const after = await (await page.request.get('/api/goals')).json()
  expect(after.kcal).not.toBe(before.kcal)
  expect((await (await page.request.get('/api/profile')).json()).answers.height_cm).toBe(180)

  // Password: the current one is checked, then the new one logs in.
  const second = 'une autre phrase longue'
  const card = page.getByRole('heading', { name: 'Mot de passe' }).locator('..').locator('..')
  await card.getByLabel('Mot de passe actuel').fill('pas le bon du tout')
  await card.getByLabel('Nouveau mot de passe').fill(second)
  await card.getByLabel('Confirmation').fill(second)
  await card.getByRole('button', { name: 'Changer le mot de passe' }).click()
  await expect(card.getByText('Mot de passe actuel incorrect.', { exact: true })).toBeVisible()
  await card.getByLabel('Mot de passe actuel').fill(first)
  await card.getByRole('button', { name: 'Changer le mot de passe' }).click()
  await expect(page.getByText('Mot de passe changé', { exact: true })).toBeVisible()
  // Still logged in here.
  await page.reload()
  await expect(page.getByRole('heading', { name: 'Identité' })).toBeVisible()
  await page.getByRole('button', { name: 'Menu du compte' }).click()
  await page.getByRole('button', { name: 'Se déconnecter' }).click()
  await page.getByLabel('Adresse e-mail', { exact: true }).fill(email)
  await page.getByLabel('Mot de passe', { exact: true }).fill(second)
  await page.getByRole('button', { name: 'Se connecter' }).click()
  await expect(page.getByRole('tab', { name: 'Jour', exact: true })).toBeVisible()
})

test('admin: accounts listed, a password reset forces a new one; users do not see /admin', async ({ page }, info) => {
  // A plain user: no link in the menu, and /admin sends back to the day view.
  await login(page)
  await page.getByRole('button', { name: 'Menu du compte' }).click()
  await expect(page.getByRole('button', { name: 'Administration' })).toHaveCount(0)
  await page.keyboard.press('Escape')
  await page.goto('/admin')
  await expect(page).toHaveURL(/\/jour$/)
  expect((await page.request.get('/api/admin/users')).status()).toBe(403)
  await page.getByRole('button', { name: 'Menu du compte' }).click()
  await page.getByRole('button', { name: 'Se déconnecter' }).click()

  // The admin: menu link, accounts with their state, nothing else.
  const target = `cible-${info.project.name}@exemple.fr`
  await page.getByLabel('Adresse e-mail', { exact: true }).fill('admin-e2e@exemple.fr')
  await page.getByLabel('Mot de passe', { exact: true }).fill('mot de passe admin e2e')
  await page.getByRole('button', { name: 'Se connecter' }).click()
  await page.getByRole('button', { name: 'Menu du compte' }).click()
  await page.getByRole('button', { name: 'Administration' }).click()
  await expect(page).toHaveURL(/\/admin$/)
  const card = page.getByTestId('admin-account').filter({ has: page.getByText(target, { exact: true }) })
  await expect(card).toHaveCount(1)
  await expect(card.getByText('Actif', { exact: true })).toBeVisible()
  await card.getByRole('button', { name: 'Réinitialiser le mot de passe' }).click()
  await page.getByRole('dialog').getByRole('button', { name: 'Réinitialiser', exact: true }).click()
  const shown = page.getByTestId('temporary-password')
  await expect(shown).toBeVisible()
  const temporary = (await shown.textContent())!.trim()
  expect(temporary).toMatch(/^[a-z0-9]{4}(-[a-z0-9]{4}){3}$/)
  await page.screenshot({ path: info.outputPath('admin.png'), fullPage: true })
  await page.getByRole('button', { name: 'Menu du compte' }).click()
  await page.getByRole('button', { name: 'Se déconnecter' }).click()

  // The user logs in with it and must choose a new password before anything else.
  await page.getByLabel('Adresse e-mail', { exact: true }).fill(target)
  await page.getByLabel('Mot de passe', { exact: true }).fill(temporary)
  await page.getByRole('button', { name: 'Se connecter' }).click()
  await expect(page.getByRole('heading', { name: 'Choisis un nouveau mot de passe' })).toBeVisible()
  await expect(page.getByRole('tab', { name: 'Jour', exact: true })).toHaveCount(0)
  await page.screenshot({ path: info.outputPath('forced-password.png'), fullPage: true })
  const next = `nouvelle phrase ${uid()} choisie`
  await page.getByLabel('Mot de passe provisoire').fill(temporary)
  await page.getByLabel('Nouveau mot de passe').fill(next)
  await page.getByLabel('Confirmation').fill(next)
  await page.getByRole('button', { name: 'Changer le mot de passe' }).click()
  await expect(page.getByRole('tab', { name: 'Jour', exact: true })).toBeVisible()
})
