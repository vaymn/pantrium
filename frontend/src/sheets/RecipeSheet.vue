<script setup lang="ts">
// The recipe editor: name, portions, slot, then the ingredient lines and the steps (one component
// each); this sheet keeps the form, the checks before saving (`recipeEditor.check`) and the save.
import Sheet from './Sheet.vue'
import { computed, reactive, ref } from 'vue'
import RecipeLinesEditor from '../components/RecipeLinesEditor.vue'
import RecipeStepsEditor from '../components/RecipeStepsEditor.vue'
import { api, type Ingredient, type Recipe, type Slot } from '../api'
import { fmt, fmt1, SLOTS } from '../format'
import { num } from '../numbers'
import { useDeleteConfirm, useSubmit } from '../composables/submit'
import { check, ingredientMap, nextKey, recipeQuantities, totals, type EditStep, type Line } from '../recipeEditor'

// Quantities converted from grams can be long decimals: edit them to the hundredth.
const round2 = (q: number) => Math.round(q * 100) / 100

// `created`: an ingredient just created from this editor; it is added to the recipe.
const props = defineProps<{ recipe: Recipe | null; ingredients: Ingredient[]; created: Ingredient | null }>()
const emit = defineEmits<{ close: []; saved: []; newIngredient: [name: string]; ingredientsChanged: [] }>()

const rec = props.recipe
const f = reactive({
  name: rec?.name ?? '',
  description: rec?.description ?? '',
  portions: (rec?.portions ?? 4) as number | '',
  default_slot: (rec?.default_slot ?? '') as Slot | '',
})
const items = ref<Line[]>((rec?.items ?? []).map((i) => ({ key: nextKey(), ingredient_id: i.ingredient_id, quantity: round2(i.quantity), unit: 'g', piece_grams: '' })))
const steps = ref<EditStep[]>(
  (rec?.steps ?? []).map((s) => ({
    key: nextKey(),
    text: s.text,
    items: s.items.map((i) => ({ ingredient_id: i.ingredient_id, quantity: i.quantity === null ? '' : round2(i.quantity) })),
  })),
)
const slotItems = [{ value: 'none', label: 'Aucun' }, ...SLOTS.map(([value, label]) => ({ value, label }))]
const slotModel = computed({
  get: () => f.default_slot || 'none',
  set: (v: string) => (f.default_slot = v === 'none' ? '' : (v as Slot)),
})
const { busy, error, run: submit } = useSubmit()
const { armed: confirmDelete, confirm } = useDeleteConfirm()

const byId = computed(() => ingredientMap(props.ingredients, items.value))
const quantities = computed(() => recipeQuantities(items.value))
const total = computed(() => totals(items.value, byId.value))
const portions = computed(() => num(f.portions))

const run = (action: () => Promise<unknown>) => submit(action, () => emit('saved'))

function save() {
  if (!f.name.trim()) return void (error.value = 'Donne un nom à la recette.')
  const p = portions.value
  if (!(p > 0) || (p * 2) % 1 !== 0) return void (error.value = 'Le nombre de portions doit être positif, par demi-portion.')
  // Lines left empty (no ingredient, no quantity) are ignored.
  items.value = items.value.filter((it) => it.ingredient_id || String(it.quantity).trim() !== '')
  const checked = check(items.value, steps.value, byId.value)
  if (typeof checked === 'string') return void (error.value = checked)
  run(async () => {
    // Reference foods become the user's ingredients first (an existing one of that name is reused).
    // Each line is pointed at its ingredient as soon as it exists, so a retry after an error
    // does not create it again.
    const made = new Map<string, string>()
    for (const l of [...items.value]) {
      if (!l.food) continue
      const tmp = l.ingredient_id
      const ing = await api.createIngredientFromFood({
        food_id: l.food.id,
        unit: l.unit,
        ...(l.unit === 'piece' ? { piece_grams: num(l.piece_grams) } : {}),
      })
      made.set(tmp, ing.id)
      for (const x of items.value) if (x.ingredient_id === tmp) Object.assign(x, { ingredient_id: ing.id, food: undefined })
      for (const st of steps.value) for (const x of st.items) if (x.ingredient_id === tmp) x.ingredient_id = ing.id
      emit('ingredientsChanged')
    }
    const id = (x: string) => made.get(x) ?? x
    const body = {
      name: f.name,
      description: f.description,
      portions: p,
      default_slot: f.default_slot || null,
      items: checked.items.map((it) => ({ ...it, ingredient_id: id(it.ingredient_id) })),
      steps: checked.steps.map((st) => ({ ...st, items: st.items.map((l) => ({ ...l, ingredient_id: id(l.ingredient_id) })) })),
    }
    await (rec ? api.updateRecipe(rec.id, body) : api.createRecipe(body))
  })
}

function remove() {
  if (!rec) return
  return confirm(() => run(() => api.deleteRecipe(rec.id)))
}
</script>

<template>
  <Sheet :title="rec ? 'Modifier la recette' : 'Nouvelle recette'" @close="emit('close')" @submit="save">
    <UFormField label="Nom"><UInput v-model="f.name" maxlength="80" placeholder="ex. Chili con carne" class="w-full" /></UFormField>
    <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
      <UFormField label="Portions"><UInput v-model="f.portions" type="number" inputmode="decimal" min="0.5" step="0.5" class="w-full" /></UFormField>
      <UFormField label="Moment habituel"><USelect v-model="slotModel" :items="slotItems" class="w-full" /></UFormField>
    </div>

    <UFormField label="Ingrédients">
      <RecipeLinesEditor v-model="items" :ingredients="ingredients" :by-id="byId" :created="created" @new-ingredient="(name: string) => emit('newIngredient', name)" />
    </UFormField>

    <p class="text-sm text-muted num">
      Total : {{ fmt(total.kcal) }} kcal · P {{ fmt1(total.protein) }} · G {{ fmt1(total.carbs) }} · L {{ fmt1(total.fat) }} g
      <template v-if="portions > 0"><br />Par portion : {{ fmt(total.kcal / portions) }} kcal · P {{ fmt1(total.protein / portions) }} · G {{ fmt1(total.carbs / portions) }} · L {{ fmt1(total.fat / portions) }} g</template>
    </p>
    <UFormField label="Étapes">
      <RecipeStepsEditor v-model="steps" :by-id="byId" :quantities="quantities" />
    </UFormField>
    <UFormField label="Remarques" hint="astuces, conservation, variantes"><UTextarea v-model="f.description" autoresize class="w-full" /></UFormField>
    <UAlert v-if="error" color="error" variant="soft" :title="error" icon="i-iconoir-warning-circle" />
    <template #actions="{ form }">
      <UButton v-if="rec" color="error" variant="soft" icon="i-iconoir-trash" :loading="busy" @click="remove">{{ confirmDelete ? 'Confirmer' : 'Supprimer' }}</UButton>
      <UButton type="submit" :form="form" :loading="busy">Enregistrer</UButton>
    </template>
  </Sheet>
</template>
