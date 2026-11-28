<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { api, type Ingredient, type Recipe } from '../api'
import { fmtPortions, r0, r1 } from '../format'
import IngredientSheet from './IngredientSheet.vue'
import RecipeSheet from './RecipeSheet.vue'

const emit = defineEmits<{ cooked: [] }>()

const recipes = ref<Recipe[]>([])
const ingredients = ref<Ingredient[]>([])
const error = ref('')
const notice = ref('')
// undefined = closed, null = new
const recipeOpen = ref<Recipe | null | undefined>(undefined)
const ingredientOpen = ref<Ingredient | null | undefined>(undefined)
// Recipe being cooked, with the batch size.
const cooking = ref<{ recipe: Recipe; scale: number; portions: number } | null>(null)
const busy = ref(false)
// Last ingredient created from the recipe editor, handed to it so it lands in the recipe.
const created = ref<Ingredient | null>(null)
// Same rule as the server: nearest half portion, at least 0.5.
const defaultPortions = (portions: number, scale: number) => Math.max(0.5, Math.round(portions * scale * 2) / 2)

async function load() {
  try {
    ;[recipes.value, ingredients.value] = await Promise.all([api.recipes(), api.ingredients()])
    error.value = ''
  } catch (e) {
    error.value = e instanceof Error ? e.message : 'Échec du chargement.'
  }
}
onMounted(load)

function startCooking(r: Recipe) {
  cooking.value = { recipe: r, scale: 1, portions: r.portions }
  notice.value = ''
  error.value = ''
}
function setScale(s: number) {
  if (!cooking.value || s <= 0) return
  cooking.value.scale = s
  cooking.value.portions = defaultPortions(cooking.value.recipe.portions, s)
}
async function cook() {
  const c = cooking.value
  if (!c || busy.value) return
  error.value = ''
  if (!(c.portions > 0) || (c.portions * 2) % 1 !== 0) return void (error.value = 'Le nombre de portions doit être positif, par demi-portion.')
  busy.value = true
  try {
    const d = await api.cookRecipe(c.recipe.id, { scale: c.scale, portions: c.portions })
    notice.value = `${d.name} : ${fmtPortions(d.portions ?? 0)} portions ajoutées à tes plats (${r0(d.kcal)} kcal la portion).`
    cooking.value = null
    emit('cooked')
  } catch (e) {
    error.value = e instanceof Error ? e.message : 'Échec, réessaie.'
  } finally {
    busy.value = false
  }
}

async function onIngredientSaved(ing: Ingredient | null) {
  const fromEditor = ingredientOpen.value === null && recipeOpen.value !== undefined
  ingredientOpen.value = undefined
  await load()
  if (fromEditor && ing) created.value = ing
}
</script>

<template>
  <section class="recipes">
    <p v-if="error" class="notice">{{ error }}</p>
    <p v-if="notice" class="hint">{{ notice }}</p>

    <div class="recipes-grid">
      <div class="col">
        <div class="week-head"><h2>Recettes</h2><button type="button" class="linkbtn" @click="recipeOpen = null">+ Nouvelle</button></div>
        <div v-if="!recipes.length" class="empty">Aucune recette. Une recette liste des ingrédients avec leurs quantités ; la cuisiner crée un plat en portions.</div>
        <div v-for="r in recipes" :key="r.id" class="card recipe">
          <button type="button" class="info" @click="recipeOpen = r">
            <b>{{ r.name }}</b>
            <span class="num">{{ fmtPortions(r.portions) }} portions · {{ r0(r.per_portion.kcal) }} kcal · P {{ r1(r.per_portion.protein) }} · G {{ r1(r.per_portion.carbs) }} · L {{ r1(r.per_portion.fat) }} / portion</span>
            <span class="ingr">{{ r.items.map((i) => `${r0(i.grams)} g ${i.ingredient}`).join(', ') || 'Aucun ingrédient' }}</span>
          </button>
          <div v-if="cooking?.recipe.id === r.id" class="cook">
            <div class="stepper" role="group" aria-label="Quantité préparée">
              <button type="button" aria-label="Diminuer la quantité" :disabled="cooking.scale <= 0.5" @click="setScale(cooking.scale - 0.5)">−</button>
              <output class="num">× {{ fmtPortions(cooking.scale) }}</output>
              <button type="button" aria-label="Augmenter la quantité" @click="setScale(cooking.scale + 0.5)">+</button>
            </div>
            <label class="hint">Portions <input v-model.number="cooking.portions" type="number" inputmode="decimal" min="0.5" step="0.5" class="small-input" /></label>
            <button type="button" class="btn primary small" :disabled="busy" @click="cook">Cuisiner</button>
            <button type="button" class="linkbtn" @click="cooking = null">Annuler</button>
          </div>
          <button v-else type="button" class="btn small" :disabled="!r.items.length" @click="startCooking(r)">Je cuisine</button>
        </div>
      </div>

      <div class="col">
        <div class="week-head"><h2>Ingrédients</h2><button type="button" class="linkbtn" @click="ingredientOpen = null">+ Nouveau</button></div>
        <div v-if="!ingredients.length" class="empty">Aucun ingrédient.</div>
        <div v-else class="card">
          <button v-for="i in ingredients" :key="i.id" type="button" class="ingrow" @click="ingredientOpen = i">
            <b>{{ i.name }}</b>
            <span class="num">{{ r0(i.kcal) }} kcal · P {{ r1(i.protein) }} · G {{ r1(i.carbs) }} · L {{ r1(i.fat) }} / 100 g{{ i.piece_g ? ` · pièce ${r0(i.piece_g)} g` : '' }}</span>
          </button>
        </div>
      </div>
    </div>

    <RecipeSheet
      v-if="recipeOpen !== undefined"
      :key="recipeOpen?.id ?? 'new'"
      :recipe="recipeOpen"
      :ingredients="ingredients"
      :created="created"
      @close="recipeOpen = undefined"
      @saved="recipeOpen = undefined; load()"
      @new-ingredient="created = null; ingredientOpen = null"
    />
    <IngredientSheet v-if="ingredientOpen !== undefined" :key="ingredientOpen?.id ?? 'new'" :ingredient="ingredientOpen" @close="ingredientOpen = undefined" @saved="onIngredientSaved" />
  </section>
</template>
