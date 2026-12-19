<script setup lang="ts">
// The recipe editor: name, portions, slot, then the lines and the steps (one component each); this
// sheet keeps the form, the checks before saving (`recipeEditor.check`) and the save.
import Sheet from './Sheet.vue'
import { computed, reactive, ref } from 'vue'
import RecipeLinesEditor from '../components/RecipeLinesEditor.vue'
import RecipeStepsEditor from '../components/RecipeStepsEditor.vue'
import { api, type Recipe, type Slot } from '../api'
import { fmt, fmt1, SLOTS } from '../format'
import { num } from '../numbers'
import { useDeleteConfirm, useSubmit } from '../composables/submit'
import { check, dropEmpty, fromItem, itemInput, nextKey, totals, type EditStep, type Line } from '../recipeEditor'

// Quantities converted from grams can be long decimals: edit them to the hundredth.
const round2 = (q: number) => Math.round(q * 100) / 100

const props = defineProps<{ recipe: Recipe | null }>()
const emit = defineEmits<{ close: []; saved: [] }>()

const rec = props.recipe
const f = reactive({
  name: rec?.name ?? '',
  description: rec?.description ?? '',
  portions: (rec?.portions ?? 4) as number | '',
  default_slot: (rec?.default_slot ?? '') as Slot | '',
})
const items = ref<Line[]>((rec?.items ?? []).map((i) => ({ ...fromItem(i), quantity: round2(i.quantity) })))
const keyOf = new Map(items.value.map((l) => [l.id, l.key]))
const steps = ref<EditStep[]>(
  (rec?.steps ?? []).map((s) => ({
    key: nextKey(),
    text: s.text,
    items: s.items.flatMap((i) => {
      const line = keyOf.get(i.item_id)
      return line === undefined ? [] : [{ line, quantity: i.quantity === null ? ('' as const) : round2(i.quantity) }]
    }),
  })),
)
const slotItems = [{ value: 'none', label: 'Aucun' }, ...SLOTS.map(([value, label]) => ({ value, label }))]
const slotModel = computed({
  get: () => f.default_slot || 'none',
  set: (v: string) => (f.default_slot = v === 'none' ? '' : (v as Slot)),
})
const { busy, error, run: submit } = useSubmit()
const { armed: confirmDelete, confirm } = useDeleteConfirm()

const total = computed(() => totals(items.value))
const portions = computed(() => num(f.portions))

const run = (action: () => Promise<unknown>) => submit(action, () => emit('saved'))

function save() {
  if (!f.name.trim()) return void (error.value = 'Donne un nom à la recette.')
  const p = portions.value
  if (!(p > 0) || (p * 2) % 1 !== 0) return void (error.value = 'Le nombre de portions doit être positif, par demi-portion.')
  // Lines left empty (no name, no quantity) are ignored.
  items.value = dropEmpty(items.value)
  const checked = check(items.value, steps.value)
  if (typeof checked === 'string') return void (error.value = checked)
  run(async () => {
    // Lines to keep among "my foods" are added first, then copied from there. Each line points at
    // its food as soon as it exists, so a retry after an error does not create it again.
    for (const l of items.value) {
      if (!l.saveOwn || l.food || l.own_food) continue
      const [kcal, protein, carbs, fat] = [l.values.kcal, l.values.protein, l.values.carbs, l.values.fat].map(num)
      const own = await api.createOwnFood({ name: l.name.trim(), unit: l.unit, kcal: kcal!, protein: protein!, carbs: carbs!, fat: fat! })
      // Sent with its values and the new origin: the server sees them equal, not edited.
      Object.assign(l, { own_food: { id: own.id, name: own.name }, saveOwn: false, dirty: true })
    }
    const body = {
      name: f.name,
      description: f.description,
      portions: p,
      default_slot: f.default_slot || null,
      items: items.value.map(itemInput),
      steps: checked.steps,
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
      <RecipeLinesEditor v-model="items" />
    </UFormField>

    <p class="text-sm text-muted num">
      Total : {{ fmt(total.kcal) }} kcal · P {{ fmt1(total.protein) }} · G {{ fmt1(total.carbs) }} · L {{ fmt1(total.fat) }} g
      <template v-if="portions > 0"><br />Par portion : {{ fmt(total.kcal / portions) }} kcal · P {{ fmt1(total.protein / portions) }} · G {{ fmt1(total.carbs / portions) }} · L {{ fmt1(total.fat / portions) }} g</template>
    </p>
    <UFormField label="Étapes">
      <RecipeStepsEditor v-model="steps" :lines="items" />
    </UFormField>
    <UFormField label="Remarques" hint="astuces, conservation, variantes"><UTextarea v-model="f.description" autoresize class="w-full" /></UFormField>
    <UAlert v-if="error" color="error" variant="soft" :title="error" icon="i-iconoir-warning-circle" />
    <template #actions="{ form }">
      <UButton v-if="rec" color="error" variant="soft" icon="i-iconoir-trash" :loading="busy" @click="remove">{{ confirmDelete ? 'Confirmer' : 'Supprimer' }}</UButton>
      <UButton type="submit" :form="form" :loading="busy">Enregistrer</UButton>
    </template>
  </Sheet>
</template>
