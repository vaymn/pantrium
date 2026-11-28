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
  <section class="flex flex-col gap-4">
    <UAlert v-if="error" color="error" variant="soft" :title="error" icon="i-iconoir-warning-circle" />
    <UAlert v-if="notice" color="success" variant="soft" :title="notice" icon="i-iconoir-check-circle" />

    <div class="recipes-grid">
      <div class="col">
        <div class="flex items-center justify-between">
          <h2 class="font-bold text-highlighted">Recettes</h2>
          <UButton variant="ghost" size="sm" icon="i-iconoir-plus" @click="recipeOpen = null">Nouvelle</UButton>
        </div>
        <UEmpty v-if="!recipes.length" variant="soft" icon="i-iconoir-book" description="Aucune recette. Une recette liste des ingrédients avec leurs quantités ; la cuisiner crée un plat en portions." />
        <UCard v-for="r in recipes" :key="r.id" class="recipe">
          <button type="button" class="flex w-full flex-col text-left" @click="recipeOpen = r">
            <b class="text-highlighted">{{ r.name }}</b>
            <span class="text-sm text-muted num">{{ fmtPortions(r.portions) }} portions · {{ r0(r.per_portion.kcal) }} kcal · P {{ r1(r.per_portion.protein) }} · G {{ r1(r.per_portion.carbs) }} · L {{ r1(r.per_portion.fat) }} / portion</span>
            <span class="text-sm italic text-muted">{{ r.items.map((i) => `${r0(i.grams)} g ${i.ingredient}`).join(', ') || 'Aucun ingrédient' }}</span>
          </button>
          <details v-if="r.steps.length || r.description" class="steps mt-2">
            <summary class="cursor-pointer text-sm font-semibold text-primary">{{ r.steps.length ? `${r.steps.length} étape${r.steps.length > 1 ? 's' : ''}` : 'Remarques' }}</summary>
            <ol v-if="r.steps.length" class="mt-2 flex list-decimal flex-col gap-1 ps-6 text-sm">
              <li v-for="(s, n) in r.steps" :key="n" class="whitespace-pre-line">{{ s }}</li>
            </ol>
            <p v-if="r.description" class="mt-2 whitespace-pre-line text-sm text-muted"><b v-if="r.steps.length">Remarques : </b>{{ r.description }}</p>
          </details>
          <div v-if="cooking?.recipe.id === r.id" class="mt-3 flex flex-wrap items-center gap-3">
            <UFieldGroup role="group" aria-label="Quantité préparée">
              <UButton color="neutral" variant="soft" icon="i-iconoir-minus" aria-label="Diminuer la quantité" :disabled="cooking.scale <= 0.5" @click="setScale(cooking.scale - 0.5)" />
              <UButton color="neutral" variant="soft" class="num min-w-14 justify-center" tabindex="-1">× {{ fmtPortions(cooking.scale) }}</UButton>
              <UButton color="neutral" variant="soft" icon="i-iconoir-plus" aria-label="Augmenter la quantité" @click="setScale(cooking.scale + 0.5)" />
            </UFieldGroup>
            <UFormField label="Portions" orientation="horizontal"><UInput v-model.number="cooking.portions" type="number" inputmode="decimal" min="0.5" step="0.5" class="w-24" /></UFormField>
            <UButton :loading="busy" @click="cook">Cuisiner</UButton>
            <UButton variant="link" color="neutral" @click="cooking = null">Annuler</UButton>
          </div>
          <UButton v-else class="mt-3" size="sm" variant="soft" icon="i-iconoir-fire-flame" :disabled="!r.items.length" @click="startCooking(r)">Je cuisine</UButton>
        </UCard>
      </div>

      <div class="col">
        <div class="flex items-center justify-between">
          <h2 class="font-bold text-highlighted">Ingrédients</h2>
          <UButton variant="ghost" size="sm" icon="i-iconoir-plus" @click="ingredientOpen = null">Nouveau</UButton>
        </div>
        <UEmpty v-if="!ingredients.length" variant="soft" icon="i-iconoir-leaf" description="Aucun ingrédient." />
        <UCard v-else>
          <button v-for="i in ingredients" :key="i.id" type="button" class="ingrow" @click="ingredientOpen = i">
            <b class="text-highlighted">{{ i.name }}</b>
            <span class="text-sm text-muted num">{{ r0(i.kcal) }} kcal · P {{ r1(i.protein) }} · G {{ r1(i.carbs) }} · L {{ r1(i.fat) }} / 100 g{{ i.piece_g ? ` · pièce ${r0(i.piece_g)} g` : '' }}</span>
          </button>
        </UCard>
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
