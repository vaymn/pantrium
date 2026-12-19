<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch, watchEffect } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useToast } from '@nuxt/ui/composables/useToast'
import { useLatestLoad } from '../composables/load'
import { changed } from '../composables/revision'
import { api, type Dish, type Recipe } from '../api'
import { fmt, fmtPortions } from '../format'
import RecipeDetail from '../components/RecipeDetail.vue'
import RecipeSheet from '../sheets/RecipeSheet.vue'

const recipes = ref<Recipe[]>([])
// Confirmations are toasts: they go away by themselves.
const toast = useToast()
// undefined = closed, null = new
const recipeOpen = ref<Recipe | null | undefined>(undefined)
// The URL holds the open recipe (/recettes/<id>, shown read-only: portions, steps, "Je cuisine").
const route = useRoute()
const router = useRouter()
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
const RECIPE_ROUTES = ['recipes', 'recipe']
const removeGuard = router.beforeEach((to) => {
  if (RECIPE_ROUTES.includes(String(to.name)) || recipeOpen.value === undefined) return true
  recipeOpen.value = undefined
  return false
})
onBeforeUnmount(removeGuard)

// Reloads after every save and when the tab comes back (recipes may come from the agent).
const { error, reload: load } = useLatestLoad(
  () => api.recipes(),
  (r) => {
    recipes.value = r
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

</script>

<template>
  <section class="flex flex-col gap-4">
    <UAlert v-if="error" color="error" variant="soft" :title="error" icon="i-iconoir-warning-circle" />

    <div class="flex items-center justify-end gap-3">
      <UButton variant="ghost" size="sm" icon="i-iconoir-plus" @click="recipeOpen = null">Nouvelle</UButton>
    </div>

    <div class="recipes-list">
      <UEmpty v-if="!recipes.length" variant="soft" icon="i-iconoir-book" description="Aucune recette. Une recette liste des ingrédients avec leurs quantités ; la cuisiner crée un plat en portions." />
      <!-- The whole card opens the recipe; every action lives there. -->
      <UCard v-for="r in recipes" :key="r.id" class="recipe" :ui="{ body: 'p-0 sm:p-0' }">
        <button type="button" class="flex w-full flex-col gap-0.5 p-4 text-left sm:p-5" @click="show(r)">
          <b class="break-words text-highlighted">{{ r.name }}</b>
          <span v-if="r.items.length" class="text-sm text-muted num">{{ fmtPortions(r.portions) }} portions · {{ fmt(r.per_portion.kcal) }} kcal / portion<template v-if="r.steps.length"> · {{ r.steps.length }} étape{{ r.steps.length > 1 ? 's' : '' }}</template></span>
          <span v-else class="text-sm text-muted">Ajoute des ingrédients<template v-if="r.steps.length"> · {{ r.steps.length }} étape{{ r.steps.length > 1 ? 's' : '' }}</template></span>
          <span v-if="r.items.length" class="truncate text-sm italic text-muted">{{ r.items.map((i) => i.name).join(', ') }}</span>
        </button>
      </UCard>
    </div>

    <RecipeDetail v-if="detail" :key="detail.id" :recipe="detail" @close="closeDetail" @edit="edit(detail)" @cooked="cooked" @duplicated="duplicated" />
    <RecipeSheet
      v-if="recipeOpen !== undefined"
      :key="recipeOpen?.id ?? 'new'"
      :recipe="recipeOpen"
      @close="recipeOpen = undefined"
      @saved="recipeOpen = undefined; load()"
    />
  </section>
</template>
