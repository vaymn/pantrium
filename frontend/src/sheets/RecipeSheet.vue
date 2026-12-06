<script setup lang="ts">
import Sheet from './Sheet.vue'
import { computed, nextTick, reactive, ref, watch } from 'vue'
import IngredientPicker from '../components/IngredientPicker.vue'
import { api, type Food, type Ingredient, type Recipe, type Slot, type Unit } from '../api'
import { fmt, fmt1, fmtQty, SLOTS, unitLabel } from '../format'
import { num } from '../numbers'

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
// A line holds one of the user's ingredients, or a reference food (`food:<code>`) that becomes an
// ingredient when the recipe is saved: its unit and piece weight are chosen on the line.
type Line = { key: number; ingredient_id: string; quantity: number | ''; food?: Food; unit: Unit; piece_grams: number | '' }
// Lines carry a stable key, like steps: removing one does not shift the pickers' state.
let lineKey = 0
const items = ref<Line[]>((rec?.items ?? []).map((i) => ({ key: lineKey++, ingredient_id: i.ingredient_id, quantity: round2(i.quantity), unit: 'g', piece_grams: '' })))
// Steps carry a stable key so moving one keeps its textarea (and focus) attached.
let stepKey = 0
type StepLink = { ingredient_id: string; quantity: number | '' }
const steps = ref(
  (rec?.steps ?? []).map((s) => ({
    key: stepKey++,
    text: s.text,
    items: s.items.map((i): StepLink => ({ ingredient_id: i.ingredient_id, quantity: i.quantity === null ? '' : round2(i.quantity) })),
  })),
)
const stepsEl = ref<HTMLElement | null>(null)
async function addStep(at = steps.value.length) {
  steps.value.splice(at, 0, { key: stepKey++, text: '', items: [] })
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
const error = ref('')
const busy = ref(false)
const confirmDelete = ref(false)

// Reference food lines count as ingredients with the food's values for the chosen unit.
const pieceUnits = [
  { value: 'g', label: 'Au poids' },
  { value: 'piece', label: 'À la pièce' },
]
function asIngredient(l: Line): Ingredient | undefined {
  const f = l.food
  if (!f) return undefined
  const k = l.unit === 'piece' ? num(l.piece_grams) / 100 || 0 : 1
  return { id: l.ingredient_id, name: f.name, unit: l.unit, kcal: f.kcal * k, protein: f.protein * k, carbs: f.carbs * k, fat: f.fat * k, food: { id: f.id, name: f.name }, piece_grams: null, created_at: '' }
}
const byId = computed(() => {
  const m = new Map(props.ingredients.map((i) => [i.id, i]))
  for (const l of items.value) {
    const v = l.ingredient_id.startsWith('food:') ? asIngredient(l) : undefined
    if (v) m.set(l.ingredient_id, v)
  }
  return m
})
const knownFoods = computed(() => items.value.flatMap((l) => (l.food ? [l.food] : [])))
const ingName = (id: string) => byId.value.get(id)?.name ?? '?'
const unitOf = (id: string) => byId.value.get(id)?.unit ?? 'g'

// Step ingredients come from the recipe's own list: quantity of each ingredient in the recipe as edited.
const recipeQty = computed(() => {
  const m = new Map<string, number>()
  for (const it of items.value) if (it.ingredient_id) m.set(it.ingredient_id, (m.get(it.ingredient_id) ?? 0) + (num(it.quantity) > 0 ? num(it.quantity) : 0))
  return m
})
const linkChoices = (s: { items: StepLink[] }): { value: string; label: string }[] =>
  [...recipeQty.value.keys()].filter((id) => !s.items.some((l) => l.ingredient_id === id)).map((id) => ({ value: id, label: ingName(id) }))
const linkIngredient = (s: { items: StepLink[] }, id: string) => id && s.items.push({ ingredient_id: id, quantity: '' })
// Recipe ingredients that no step mentions (shown once steps start listing ingredients).
const unused = computed(() =>
  steps.value.some((s) => s.items.length) ? [...recipeQty.value.keys()].filter((id) => !steps.value.some((s) => s.items.some((l) => l.ingredient_id === id))) : [],
)
// Links to an ingredient no longer in the recipe are kept while editing (putting it back restores
// them), shown as such, and left out when saving.
const inRecipe = (id: string) => recipeQty.value.has(id)
const linkNotice = computed(() => {
  const gone = new Map<string, number[]>()
  steps.value.forEach((s, n) => s.items.forEach((l) => inRecipe(l.ingredient_id) || gone.set(l.ingredient_id, [...(gone.get(l.ingredient_id) ?? []), n + 1])))
  return gone.size
    ? [...gone].map(([id, ns]) => `${ingName(id)} n'est plus dans la recette : retiré de l'étape ${ns.join(', ')} à l'enregistrement`).join(' ; ') + '.'
    : ''
})

// Live totals from the ingredients' macros per 100 g or per piece (the server computes the same).
const total = computed(() =>
  items.value.reduce(
    (t, it) => {
      const ing = byId.value.get(it.ingredient_id)
      const q = num(it.quantity)
      if (!ing || !(q > 0)) return t
      const k = ing.unit === 'piece' ? q : q / 100
      return { kcal: t.kcal + ing.kcal * k, protein: t.protein + ing.protein * k, carbs: t.carbs + ing.carbs * k, fat: t.fat + ing.fat * k }
    },
    { kcal: 0, protein: 0, carbs: 0, fat: 0 },
  ),
)
const portions = computed(() => num(f.portions))

const addItem = () => items.value.push({ key: lineKey++, ingredient_id: '', quantity: '', unit: 'g', piece_grams: '' })
if (!items.value.length) addItem()
function picked(l: Line, v: string) {
  l.ingredient_id = v
  if (!v.startsWith('food:')) l.food = undefined
}
// "Créer “…”": the ingredient sheet opens over the recipe; the new ingredient fills that line.
let createFor = -1
function createIngredient(key: number, name: string) {
  createFor = key
  emit('newIngredient', name)
}

watch(
  () => props.created,
  (ing) => {
    if (!ing) return
    const line = items.value.find((l) => l.key === createFor)
    if (line) Object.assign(line, { ingredient_id: ing.id, food: undefined })
    else items.value.push({ key: lineKey++, ingredient_id: ing.id, quantity: '', unit: 'g', piece_grams: '' })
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
  // Lines left empty (no ingredient, no quantity) are ignored.
  items.value = items.value.filter((it) => it.ingredient_id || String(it.quantity).trim() !== '')
  const pieceless = items.value.find((it) => it.food && it.unit === 'piece' && !(num(it.piece_grams) > 0))
  if (pieceless) return void (error.value = `${pieceless.food!.name} : indique le poids d'une pièce en grammes.`)
  const twice = items.value.find((a, i) => a.food && items.value.some((b, j) => j !== i && b.ingredient_id === a.ingredient_id && (b.unit !== a.unit || num(b.piece_grams) !== num(a.piece_grams))))
  if (twice) return void (error.value = `${twice.food!.name} est sur deux lignes comptées différemment : garde une seule façon de le compter.`)
  const list = items.value.map((it) => ({ ingredient_id: it.ingredient_id, quantity: num(it.quantity) }))
  if (list.some((it) => !it.ingredient_id || !(it.quantity > 0))) return void (error.value = 'Chaque ligne doit avoir un ingrédient et une quantité positive.')
  const frac = list.find((it) => !Number.isInteger(it.quantity))
  if (frac) return void (error.value = `${ingName(frac.ingredient_id)} : quantité en nombre entier (${unitLabel(unitOf(frac.ingredient_id))}).`)
  const stepList = steps.value
    .filter((s) => s.text.trim())
    .map((s) => ({ text: s.text.trim(), items: s.items.filter((l) => inRecipe(l.ingredient_id)).map((l) => ({ ingredient_id: l.ingredient_id, quantity: String(l.quantity).trim() === '' ? null : num(l.quantity) })) }))
  if (stepList.some((s) => [...s.text].length > 1000)) return void (error.value = 'Une étape fait au plus 1 000 caractères.')
  // Partial quantities: each > 0, and together at most the recipe's quantity (same rule as the server).
  const parts = new Map<string, number>()
  for (const l of stepList.flatMap((s) => s.items)) {
    if (l.quantity === null) continue
    if (!(l.quantity > 0) || !Number.isInteger(l.quantity))
      return void (error.value = `Quantité d'étape pour ${ingName(l.ingredient_id)} : un nombre entier positif.`)
    parts.set(l.ingredient_id, (parts.get(l.ingredient_id) ?? 0) + l.quantity)
  }
  const over = [...parts].find(([id, g]) => g > (recipeQty.value.get(id) ?? 0) + 1e-9)
  if (over) return void (error.value = `${ingName(over[0])} : les quantités des étapes dépassent celle de la recette (${fmtQty(recipeQty.value.get(over[0]) ?? 0, unitOf(over[0]))}).`)
  if (stepList.length > 100) return void (error.value = '100 étapes au plus.')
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
      items: list.map((it) => ({ ...it, ingredient_id: id(it.ingredient_id) })),
      steps: stepList.map((st) => ({ ...st, items: st.items.map((l) => ({ ...l, ingredient_id: id(l.ingredient_id) })) })),
    }
    await (rec ? api.updateRecipe(rec.id, body) : api.createRecipe(body))
  })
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
        <div v-for="(it, n) in items" :key="it.key" class="flex flex-col gap-1">
          <div class="itemrow">
            <IngredientPicker
              :model-value="it.ingredient_id || undefined"
              :ingredients="ingredients"
              :known-foods="knownFoods"
              create
              :aria-label="`Ingrédient ${n + 1}`"
              @update:model-value="(v: string) => picked(it, v)"
              @food="(food: Food) => (it.food = food)"
              @create="(name: string) => createIngredient(it.key, name)"
            />
            <UInput
              v-model="it.quantity"
              type="number"
              inputmode="decimal"
              min="0"
              step="1"
              :aria-label="`Quantité de l'ingrédient ${n + 1}`"
            >
              <template #trailing><span class="text-xs text-muted">{{ unitLabel(unitOf(it.ingredient_id)) }}</span></template>
            </UInput>
            <UButton color="neutral" variant="ghost" icon="i-iconoir-xmark" :aria-label="`Retirer l'ingrédient ${n + 1}`" @click="items.splice(n, 1)" />
          </div>
          <!-- A reference food: how to count it; it joins the user's ingredients on save. -->
          <div v-if="it.food" class="foodrow">
            <USelect v-model="it.unit" :items="pieceUnits" size="sm" :aria-label="`Compter ${it.food.name}`" />
            <UInput
              v-if="it.unit === 'piece'"
              v-model="it.piece_grams"
              type="number"
              inputmode="decimal"
              min="0"
              size="sm"
              placeholder="poids"
              :aria-label="`Poids d'une pièce de ${it.food.name}`"
              class="w-28"
            >
              <template #trailing><span class="text-xs text-muted">g / pièce</span></template>
            </UInput>
            <span class="text-xs text-muted">ajouté à tes ingrédients à l'enregistrement</span>
          </div>
        </div>
        <div class="flex flex-wrap gap-2">
          <UButton variant="soft" icon="i-iconoir-plus" @click="addItem">Ingrédient</UButton>
        </div>
      </div>
    </UFormField>

    <p class="text-sm text-muted num">
      Total : {{ fmt(total.kcal) }} kcal · P {{ fmt1(total.protein) }} · G {{ fmt1(total.carbs) }} · L {{ fmt1(total.fat) }} g
      <template v-if="portions > 0"><br />Par portion : {{ fmt(total.kcal / portions) }} kcal · P {{ fmt1(total.protein / portions) }} · G {{ fmt1(total.carbs / portions) }} · L {{ fmt1(total.fat / portions) }} g</template>
    </p>
    <UFormField label="Étapes">
      <div ref="stepsEl" class="flex flex-col gap-2">
        <div v-for="(s, n) in steps" :key="s.key" class="steprow">
          <span class="stepnum num" aria-hidden="true">{{ n + 1 }}</span>
          <div class="flex min-w-0 flex-col gap-1">
            <UTextarea v-model="s.text" autoresize :rows="1" :aria-label="`Étape ${n + 1}`" class="w-full" @keydown="stepKeydown($event, n)" />
            <div v-for="(l, k) in s.items" :key="l.ingredient_id" class="linkrow" :class="{ 'opacity-50': !inRecipe(l.ingredient_id) }">
              <span class="truncate text-sm" :class="{ 'line-through': !inRecipe(l.ingredient_id) }">{{ ingName(l.ingredient_id) }}</span>
              <UInput
                v-model="l.quantity"
                type="number"
                inputmode="decimal"
                min="0"
                step="1"
                size="sm"
                placeholder="tout"
                :title="`Vide : toute la quantité de la recette (${fmtQty(recipeQty.get(l.ingredient_id) ?? 0, unitOf(l.ingredient_id))})`"
                :aria-label="`Quantité de ${ingName(l.ingredient_id)} à l'étape ${n + 1}`"
              >
                <!-- Unit inside the field (as in the ingredient list): fields line up whatever the unit. -->
                <template #trailing><span class="text-xs text-muted">{{ unitLabel(unitOf(l.ingredient_id)) }}</span></template>
              </UInput>
              <UButton color="neutral" variant="ghost" size="xs" icon="i-iconoir-xmark" :aria-label="`Retirer ${ingName(l.ingredient_id)} de l'étape ${n + 1}`" @click="s.items.splice(k, 1)" />
            </div>
            <!-- Re-created after each pick (key): an uncontrolled select kept the picked id, which
                 then showed raw once that ingredient left the choices. -->
            <USelect
              v-if="linkChoices(s).length"
              :key="`${s.key}-${s.items.length}`"
              :model-value="undefined"
              :items="linkChoices(s)"
              size="sm"
              variant="ghost"
              placeholder="+ ingrédient utilisé"
              :aria-label="`Ajouter un ingrédient à l'étape ${n + 1}`"
              class="w-fit"
              @update:model-value="(id: string) => linkIngredient(s, id)"
            />
          </div>
          <div class="flex">
            <UButton color="neutral" variant="ghost" size="sm" icon="i-iconoir-nav-arrow-up" data-move="-1" :aria-label="`Monter l'étape ${n + 1}`" :disabled="n === 0" @click="moveStep(n, -1)" />
            <UButton color="neutral" variant="ghost" size="sm" icon="i-iconoir-nav-arrow-down" data-move="1" :aria-label="`Descendre l'étape ${n + 1}`" :disabled="n === steps.length - 1" @click="moveStep(n, 1)" />
            <UButton color="neutral" variant="ghost" size="sm" icon="i-iconoir-xmark" :aria-label="`Supprimer l'étape ${n + 1}`" @click="removeStep(n)" />
          </div>
        </div>
        <div><UButton ref="addStepBtn" variant="soft" icon="i-iconoir-plus" @click="addStep()">Étape</UButton></div>
        <p v-if="linkNotice" class="text-sm text-warning" role="status">{{ linkNotice }}</p>
        <p v-if="unused.length" class="text-sm text-muted">Pas encore utilisé dans une étape : {{ unused.map(ingName).join(', ') }}</p>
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
