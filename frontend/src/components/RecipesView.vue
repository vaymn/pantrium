<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useToast } from '@nuxt/ui/composables/useToast'
import { api, type Dish, type Ingredient, type Recipe } from '../api'
import { fmt, fmt1, fmtPortions, fmtQty, perLabel } from '../format'
import IngredientSheet from './IngredientSheet.vue'
import RecipeDetail from './RecipeDetail.vue'
import RecipeSheet from './RecipeSheet.vue'

const emit = defineEmits<{ cooked: [] }>()

const recipes = ref<Recipe[]>([])
const ingredients = ref<Ingredient[]>([])
const error = ref('')
// Confirmations are toasts: they go away by themselves.
const toast = useToast()
// undefined = closed, null = new
const recipeOpen = ref<Recipe | null | undefined>(undefined)
const ingredientOpen = ref<Ingredient | null | undefined>(undefined)
// Recipe shown read-only (portions, steps, "Je cuisine").
const detail = ref<Recipe | null>(null)
// Last ingredient created from the recipe editor, handed to it so it lands in the recipe.
const created = ref<Ingredient | null>(null)

async function load() {
  try {
    ;[recipes.value, ingredients.value] = await Promise.all([api.recipes(), api.ingredients()])
    error.value = ''
  } catch (e) {
    error.value = e instanceof Error ? e.message : 'Échec du chargement.'
  }
}
onMounted(load)

function cooked(d: Dish) {
  detail.value = null
  toast.add({
    title: `${d.name} : ${fmtPortions(d.portions ?? 0)} portions ajoutées à tes plats`,
    description: `${fmt(d.kcal)} kcal la portion`,
    icon: 'i-iconoir-check-circle',
    color: 'success',
  })
  error.value = ''
  emit('cooked')
}
// A copy opens straight in the editor; the list reloads behind it.
function duplicated(copy: Recipe) {
  detail.value = null
  recipeOpen.value = copy
  load()
}
function edit(r: Recipe) {
  detail.value = null
  recipeOpen.value = r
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

    <div class="recipes-grid">
      <div class="col">
        <div class="flex items-center justify-between">
          <h2 class="font-bold text-highlighted">Recettes</h2>
          <UButton variant="ghost" size="sm" icon="i-iconoir-plus" @click="recipeOpen = null">Nouvelle</UButton>
        </div>
        <UEmpty v-if="!recipes.length" variant="soft" icon="i-iconoir-book" description="Aucune recette. Une recette liste des ingrédients avec leurs quantités ; la cuisiner crée un plat en portions." />
        <UCard v-for="r in recipes" :key="r.id" class="recipe">
          <button type="button" class="flex w-full flex-col text-left" @click="detail = r">
            <b class="text-highlighted">{{ r.name }}</b>
            <span class="text-sm text-muted num">{{ fmtPortions(r.portions) }} portions · {{ fmt(r.per_portion.kcal) }} kcal · P {{ fmt1(r.per_portion.protein) }} · G {{ fmt1(r.per_portion.carbs) }} · L {{ fmt1(r.per_portion.fat) }} / portion</span>
            <span class="text-sm italic text-muted">{{ r.items.map((i) => `${fmtQty(i.quantity, i.unit)} ${i.ingredient}`).join(', ') || 'Aucun ingrédient' }}</span>
          </button>
          <details v-if="r.steps.length || r.description" class="steps mt-2">
            <summary class="cursor-pointer text-sm font-semibold text-primary">{{ r.steps.length ? `${r.steps.length} étape${r.steps.length > 1 ? 's' : ''}` : 'Remarques' }}</summary>
            <ol v-if="r.steps.length" class="mt-2 flex list-decimal flex-col gap-1 ps-6 text-sm">
              <li v-for="(s, n) in r.steps" :key="n" class="whitespace-pre-line">{{ s.text }}</li>
            </ol>
            <p v-if="r.description" class="mt-2 whitespace-pre-line text-sm text-muted"><b v-if="r.steps.length">Remarques : </b>{{ r.description }}</p>
          </details>
          <div class="mt-3 flex flex-wrap gap-2">
            <UButton size="sm" variant="soft" icon="i-iconoir-fire-flame" :disabled="!r.items.length" @click="detail = r">Je cuisine</UButton>
            <UButton size="sm" variant="ghost" color="neutral" icon="i-iconoir-edit-pencil" :aria-label="`Modifier ${r.name}`" @click="recipeOpen = r" />
          </div>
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
            <span class="text-sm text-muted num">{{ fmt(i.kcal) }} kcal · P {{ fmt1(i.protein) }} · G {{ fmt1(i.carbs) }} · L {{ fmt1(i.fat) }} / {{ perLabel(i.unit) }}</span>
          </button>
        </UCard>
      </div>
    </div>

    <RecipeDetail v-if="detail" :key="detail.id" :recipe="detail" :ingredients="ingredients" @close="detail = null" @edit="edit(detail)" @cooked="cooked" @duplicated="duplicated" />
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
