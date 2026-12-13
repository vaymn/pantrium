<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch, watchEffect } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useToast } from '@nuxt/ui/composables/useToast'
import { useLatestLoad } from '../composables/load'
import { changed } from '../composables/revision'
import { api, type Dish, type Ingredient, type Recipe } from '../api'
import { fmt, fmt1, fmtPortions, perLabel } from '../format'
import type { TabsItem } from '@nuxt/ui'
import IngredientSheet from '../sheets/IngredientSheet.vue'
import RecipeDetail from '../components/RecipeDetail.vue'
import RecipeSheet from '../sheets/RecipeSheet.vue'

const subs: TabsItem[] = [
  { label: 'Recettes', value: 'recipes', icon: 'i-iconoir-book' },
  { label: 'Ingrédients', value: 'ingredients', icon: 'i-iconoir-leaf' },
]

const recipes = ref<Recipe[]>([])
const ingredients = ref<Ingredient[]>([])
// Confirmations are toasts: they go away by themselves.
const toast = useToast()
// undefined = closed, null = new
const recipeOpen = ref<Recipe | null | undefined>(undefined)
const ingredientOpen = ref<Ingredient | null | undefined>(undefined)
// The URL holds the sub-tab (/recettes, /recettes/ingredients) and the open recipe
// (/recettes/<id>, shown read-only: portions, steps, "Je cuisine").
const route = useRoute()
const router = useRouter()
const sub = computed({
  get: () => (route.name === 'ingredients' ? 'ingredients' : 'recipes'),
  set: (v: string) => void router.push(v === 'ingredients' ? '/recettes/ingredients' : '/recettes'),
})
const loaded = ref(false)
const detail = computed(() => (route.name === 'recipe' ? (recipes.value.find((r) => r.id === route.params.id) ?? null) : null))
function show(r: Recipe) {
  router.push(`/recettes/${r.id}`)
}
// Closing goes back when the list is the previous page (so "back" does not reopen it), else replaces.
function closeDetail() {
  if (route.name !== 'recipe') return
  if (window.history.state?.back === '/recettes') router.back()
  else router.replace('/recettes')
}
// Unknown, deleted or someone else's recipe: back to the list, without an error.
watch([loaded, () => route.fullPath], () => {
  if (loaded.value && route.name === 'recipe' && !detail.value) router.replace('/recettes')
})
watchEffect(() => {
  if (route.name === 'recipe') document.title = `${detail.value ? `${detail.value.name} · ` : ''}Recettes · Pantrium`
})
// Leaving Recettes (back / forward) while an editor is open closes the editor instead: the view
// would unmount and drop what was typed. Moves inside Recettes keep the view, and the editor.
const RECIPE_ROUTES = ['recipes', 'ingredients', 'recipe']
const removeGuard = router.beforeEach((to) => {
  if (RECIPE_ROUTES.includes(String(to.name)) || (recipeOpen.value === undefined && ingredientOpen.value === undefined)) return true
  if (ingredientOpen.value !== undefined) ingredientOpen.value = undefined
  else recipeOpen.value = undefined
  return false
})
onBeforeUnmount(removeGuard)
// Last ingredient created from the recipe editor, handed to it so it lands in the recipe.
const created = ref<Ingredient | null>(null)
// Name typed in the recipe editor's search, to prefill the new ingredient.
const newName = ref('')

// Reloads after every save and when the tab comes back (recipes may come from the agent).
const { error, reload: load } = useLatestLoad(
  () => Promise.all([api.recipes(), api.ingredients()]),
  ([r, i]) => {
    recipes.value = r
    ingredients.value = i
    loaded.value = true
  },
)

function cooked(d: Dish) {
  closeDetail()
  toast.add({
    title: `${d.name} : ${fmtPortions(d.portions ?? 0)} portions ajoutées à tes plats`,
    description: `${fmt(d.kcal)} kcal la portion`,
    icon: 'i-iconoir-check-circle',
    color: 'success',
  })
  error.value = ''
  changed()
}
// A copy opens straight in the editor; the list reloads behind it.
function duplicated(copy: Recipe) {
  closeDetail()
  recipeOpen.value = copy
  load()
}
function edit(r: Recipe) {
  closeDetail()
  recipeOpen.value = r
}

async function onIngredientSaved(ing: Ingredient | null) {
  const fromEditor = ingredientOpen.value === null && recipeOpen.value !== undefined
  ingredientOpen.value = undefined
  newName.value = ''
  await load()
  if (fromEditor && ing) {
    // The reload may have been overtaken by a newer one still in flight: the editor needs the
    // ingredient in its list now.
    if (!ingredients.value.some((i) => i.id === ing.id)) ingredients.value = [...ingredients.value, ing]
    created.value = ing
  }
}
</script>

<template>
  <section class="flex flex-col gap-4">
    <UAlert v-if="error" color="error" variant="soft" :title="error" icon="i-iconoir-warning-circle" />

    <div class="flex items-center justify-between gap-3">
      <UTabs v-model="sub" :items="subs" :content="false" variant="pill" size="md" role="group" aria-label="Recettes ou ingrédients" :ui="{ indicator: 'hidden', trigger: 'grow-0 px-4 rounded-full data-[state=active]:bg-primary data-[state=active]:text-inverted' }" />
      <UButton v-if="sub === 'recipes'" variant="ghost" size="sm" icon="i-iconoir-plus" @click="recipeOpen = null">Nouvelle</UButton>
      <UButton v-else variant="ghost" size="sm" icon="i-iconoir-plus" @click="newName = ''; ingredientOpen = null">Nouveau</UButton>
    </div>

    <div v-if="sub === 'recipes'" class="recipes-list">
      <UEmpty v-if="!recipes.length" variant="soft" icon="i-iconoir-book" description="Aucune recette. Une recette liste des ingrédients avec leurs quantités ; la cuisiner crée un plat en portions." />
      <!-- The whole card opens the recipe; every action lives there. -->
      <UCard v-for="r in recipes" :key="r.id" class="recipe" :ui="{ body: 'p-0 sm:p-0' }">
        <button type="button" class="flex w-full flex-col gap-0.5 p-4 text-left sm:p-5" @click="show(r)">
          <b class="break-words text-highlighted">{{ r.name }}</b>
          <span v-if="r.items.length" class="text-sm text-muted num">{{ fmtPortions(r.portions) }} portions · {{ fmt(r.per_portion.kcal) }} kcal / portion<template v-if="r.steps.length"> · {{ r.steps.length }} étape{{ r.steps.length > 1 ? 's' : '' }}</template></span>
          <span v-else class="text-sm text-muted">Ajoute des ingrédients<template v-if="r.steps.length"> · {{ r.steps.length }} étape{{ r.steps.length > 1 ? 's' : '' }}</template></span>
          <span v-if="r.items.length" class="truncate text-sm italic text-muted">{{ r.items.map((i) => i.ingredient).join(', ') }}</span>
        </button>
      </UCard>
    </div>

    <template v-else>
      <UEmpty v-if="!ingredients.length" variant="soft" icon="i-iconoir-leaf" description="Aucun ingrédient." />
      <UCard v-else>
        <button v-for="i in ingredients" :key="i.id" type="button" class="ingrow" @click="ingredientOpen = i">
          <b class="text-highlighted">{{ i.name }}</b>
          <span class="text-sm text-muted num">{{ fmt(i.kcal) }} kcal · P {{ fmt1(i.protein) }} · G {{ fmt1(i.carbs) }} · L {{ fmt1(i.fat) }} / {{ perLabel(i.unit) }}</span>
        </button>
      </UCard>
    </template>

    <RecipeDetail v-if="detail" :key="detail.id" :recipe="detail" :ingredients="ingredients" @close="closeDetail" @edit="edit(detail)" @cooked="cooked" @duplicated="duplicated" />
    <RecipeSheet
      v-if="recipeOpen !== undefined"
      :key="recipeOpen?.id ?? 'new'"
      :recipe="recipeOpen"
      :ingredients="ingredients"
      :created="created"
      @close="recipeOpen = undefined"
      @saved="recipeOpen = undefined; load()"
      @new-ingredient="(name: string) => { created = null; newName = name; ingredientOpen = null }"
      @ingredients-changed="load"
    />
    <IngredientSheet
      v-if="ingredientOpen !== undefined"
      :key="ingredientOpen?.id ?? 'new'"
      :ingredient="ingredientOpen"
      :name="ingredientOpen ? undefined : newName"
      @close="ingredientOpen = undefined; newName = ''"
      @saved="onIngredientSaved"
    />
  </section>
</template>
