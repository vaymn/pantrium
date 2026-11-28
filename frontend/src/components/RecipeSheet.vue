<script setup lang="ts">
import Sheet from './Sheet.vue'
import { computed, nextTick, reactive, ref, watch } from 'vue'
import { api, type Ingredient, type Recipe, type Slot } from '../api'
import { SLOTS, r0, r1 } from '../format'
import { num } from '../numbers'

// `created`: an ingredient just created from this editor; it is added to the recipe.
const props = defineProps<{ recipe: Recipe | null; ingredients: Ingredient[]; created: Ingredient | null }>()
const emit = defineEmits<{ close: []; saved: []; newIngredient: [] }>()

const rec = props.recipe
const f = reactive({
  name: rec?.name ?? '',
  description: rec?.description ?? '',
  portions: (rec?.portions ?? 4) as number | '',
  default_slot: (rec?.default_slot ?? '') as Slot | '',
})
const items = ref((rec?.items ?? []).map((i) => ({ ingredient_id: i.ingredient_id, grams: i.grams as number | '' })))
// Steps carry a stable key so moving one keeps its textarea (and focus) attached.
let stepKey = 0
const steps = ref((rec?.steps ?? []).map((text) => ({ key: stepKey++, text })))
const stepsEl = ref<HTMLElement | null>(null)
async function addStep(at = steps.value.length) {
  steps.value.splice(at, 0, { key: stepKey++, text: '' })
  await nextTick()
  stepsEl.value?.querySelectorAll('textarea')[at]?.focus()
}
function moveStep(n: number, by: -1 | 1) {
  const to = n + by
  if (to < 0 || to >= steps.value.length) return
  const [s] = steps.value.splice(n, 1)
  steps.value.splice(to, 0, s!)
  // Keep keyboard focus on the moved step: same arrow, or the other one at either end.
  nextTick(() => {
    const btn = (d: number) => stepsEl.value?.querySelectorAll<HTMLButtonElement>(`button[data-move="${d}"]`)[to]
    const b = btn(by)
    ;(b && !b.disabled ? b : btn(-by))?.focus()
  })
}
// Deleting a step moves focus to the next step, the previous one, or the add button.
const addStepBtn = ref<{ $el: HTMLElement } | null>(null)
function removeStep(n: number) {
  steps.value.splice(n, 1)
  nextTick(() => {
    const areas = stepsEl.value?.querySelectorAll('textarea')
    ;(areas?.[Math.min(n, (areas?.length ?? 0) - 1)] ?? addStepBtn.value?.$el)?.focus()
  })
}
// Enter in the last step starts a new one; Shift+Enter keeps a line break.
function stepKeydown(e: KeyboardEvent, n: number) {
  if (e.key !== 'Enter' || e.shiftKey || e.isComposing || n !== steps.value.length - 1) return
  e.preventDefault()
  addStep()
}
const slotItems = [{ value: 'none', label: 'Aucun' }, ...SLOTS.map(([value, label]) => ({ value, label }))]
const slotModel = computed({
  get: () => f.default_slot || 'none',
  set: (v: string) => (f.default_slot = v === 'none' ? '' : (v as Slot)),
})
const ingredientItems = computed(() => props.ingredients.map((i) => ({ value: i.id, label: i.name })))
const error = ref('')
const busy = ref(false)
const confirmDelete = ref(false)

const byId = computed(() => new Map(props.ingredients.map((i) => [i.id, i])))

// Live totals from the ingredients' macros per 100 g (the server computes the same).
const total = computed(() =>
  items.value.reduce(
    (t, it) => {
      const ing = byId.value.get(it.ingredient_id)
      const g = num(it.grams)
      if (!ing || !(g > 0)) return t
      const k = g / 100
      return { kcal: t.kcal + ing.kcal * k, protein: t.protein + ing.protein * k, carbs: t.carbs + ing.carbs * k, fat: t.fat + ing.fat * k }
    },
    { kcal: 0, protein: 0, carbs: 0, fat: 0 },
  ),
)
const portions = computed(() => num(f.portions))
const pieces = (it: { ingredient_id: string; grams: number | '' }) => {
  const p = byId.value.get(it.ingredient_id)?.piece_g
  const g = num(it.grams)
  return p && g > 0 ? `≈ ${r1(g / p).toLocaleString('fr-FR')} pièce(s)` : ''
}

const addItem = () => items.value.push({ ingredient_id: props.ingredients[0]?.id ?? '', grams: '' })

watch(
  () => props.created,
  (ing) => {
    if (!ing) return
    // Fill the last line if it has no quantity yet, otherwise add a line.
    const last = items.value[items.value.length - 1]
    if (last && String(last.grams).trim() === '') last.ingredient_id = ing.id
    else items.value.push({ ingredient_id: ing.id, grams: '' })
  },
)

async function run(action: () => Promise<unknown>) {
  busy.value = true
  error.value = ''
  try {
    await action()
    emit('saved')
  } catch (e) {
    error.value = e instanceof Error ? e.message : 'Échec, réessaie.'
  } finally {
    busy.value = false
  }
}

function save() {
  if (!f.name.trim()) return void (error.value = 'Donne un nom à la recette.')
  const p = portions.value
  if (!(p > 0) || (p * 2) % 1 !== 0) return void (error.value = 'Le nombre de portions doit être positif, par demi-portion.')
  const list = items.value.map((it) => ({ ingredient_id: it.ingredient_id, grams: num(it.grams) }))
  if (list.some((it) => !it.ingredient_id || !(it.grams > 0))) return void (error.value = 'Chaque ligne doit avoir un ingrédient et une quantité positive.')
  const stepList = steps.value.map((s) => s.text.trim()).filter(Boolean)
  if (stepList.some((s) => [...s].length > 1000)) return void (error.value = 'Une étape fait au plus 1 000 caractères.')
  if (stepList.length > 100) return void (error.value = '100 étapes au plus.')
  const body = { name: f.name, description: f.description, portions: p, default_slot: f.default_slot || null, items: list, steps: stepList }
  run(() => (rec ? api.updateRecipe(rec.id, body) : api.createRecipe(body)))
}

function remove() {
  if (!rec) return
  if (!confirmDelete.value) {
    confirmDelete.value = true
    setTimeout(() => (confirmDelete.value = false), 3000)
    return
  }
  run(() => api.deleteRecipe(rec.id))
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
      <div class="flex flex-col gap-2">
        <p v-if="!ingredients.length" class="text-sm text-muted">Crée d'abord tes ingrédients (macros pour 100 g).</p>
        <div v-for="(it, n) in items" :key="n" class="flex flex-col gap-1">
          <div class="itemrow">
            <USelect v-model="it.ingredient_id" :items="ingredientItems" :aria-label="`Ingrédient ${n + 1}`" class="w-full" />
            <UInput v-model="it.grams" type="number" inputmode="decimal" min="0" placeholder="g" :aria-label="`Quantité en grammes de l'ingrédient ${n + 1}`" />
            <UButton color="neutral" variant="ghost" icon="i-iconoir-xmark" :aria-label="`Retirer l'ingrédient ${n + 1}`" @click="items.splice(n, 1)" />
          </div>
          <span v-if="pieces(it)" class="text-xs text-muted num">{{ pieces(it) }}</span>
        </div>
        <div class="flex flex-wrap gap-2">
          <UButton variant="soft" icon="i-iconoir-plus" :disabled="!ingredients.length" @click="addItem">Ingrédient</UButton>
          <UButton variant="link" @click="emit('newIngredient')">Nouvel ingrédient…</UButton>
        </div>
      </div>
    </UFormField>

    <p class="text-sm text-muted num">
      Total : {{ r0(total.kcal) }} kcal · P {{ r1(total.protein) }} · G {{ r1(total.carbs) }} · L {{ r1(total.fat) }} g
      <template v-if="portions > 0"><br />Par portion : {{ r0(total.kcal / portions) }} kcal · P {{ r1(total.protein / portions) }} · G {{ r1(total.carbs / portions) }} · L {{ r1(total.fat / portions) }} g</template>
    </p>
    <UFormField label="Étapes">
      <div ref="stepsEl" class="flex flex-col gap-2">
        <div v-for="(s, n) in steps" :key="s.key" class="steprow">
          <span class="stepnum num" aria-hidden="true">{{ n + 1 }}</span>
          <UTextarea v-model="s.text" autoresize :rows="1" :aria-label="`Étape ${n + 1}`" class="w-full" @keydown="stepKeydown($event, n)" />
          <div class="flex">
            <UButton color="neutral" variant="ghost" size="sm" icon="i-iconoir-nav-arrow-up" data-move="-1" :aria-label="`Monter l'étape ${n + 1}`" :disabled="n === 0" @click="moveStep(n, -1)" />
            <UButton color="neutral" variant="ghost" size="sm" icon="i-iconoir-nav-arrow-down" data-move="1" :aria-label="`Descendre l'étape ${n + 1}`" :disabled="n === steps.length - 1" @click="moveStep(n, 1)" />
            <UButton color="neutral" variant="ghost" size="sm" icon="i-iconoir-xmark" :aria-label="`Supprimer l'étape ${n + 1}`" @click="removeStep(n)" />
          </div>
        </div>
        <div><UButton ref="addStepBtn" variant="soft" icon="i-iconoir-plus" @click="addStep()">Étape</UButton></div>
      </div>
    </UFormField>
    <UFormField label="Remarques" hint="astuces, conservation, variantes"><UTextarea v-model="f.description" autoresize class="w-full" /></UFormField>
    <UAlert v-if="error" color="error" variant="soft" :title="error" icon="i-iconoir-warning-circle" />
    <template #actions="{ form }">
      <UButton v-if="rec" color="error" variant="soft" icon="i-iconoir-trash" :loading="busy" @click="remove">{{ confirmDelete ? 'Confirmer' : 'Supprimer' }}</UButton>
      <UButton type="submit" :form="form" :loading="busy">Enregistrer</UButton>
    </template>
  </Sheet>
</template>
