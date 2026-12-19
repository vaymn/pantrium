<script setup lang="ts">
// The recipe's lines. A new line starts with a search (my foods, reference foods, or "Créer “…”"
// to type the values); a chosen line shows its name, quantity and origin, and its values on demand.
// Lines are copies: changing a food elsewhere never changes them; "Reprendre" copies it again.
import { reactive, ref } from 'vue'
import { api, errorMessage, type Food, type OwnFood, type Unit } from '../api'
import { fmt1, perLabel, unitLabel } from '../format'
import { foodValues, isEdited, newLine, pickFood, pickOwn, type Line } from '../recipeEditor'
import FoodPicker from './FoodPicker.vue'

const lines = defineModel<Line[]>({ required: true })

// Lines still waiting for a food, and lines whose values are shown.
const picking = reactive(new Set<number>())
const open = reactive(new Set<number>())
const message = ref('')

const units = [
  { value: 'g', label: 'Au poids (pour 100 g)' },
  { value: 'piece', label: 'À la pièce' },
]

function add() {
  const l = newLine()
  lines.value.push(l)
  picking.add(l.key)
}
if (!lines.value.length) add()
const remove = (n: number) => lines.value.splice(n, 1)

function chooseFood(l: Line, f: Food) {
  pickFood(l, f)
  picking.delete(l.key)
  // By piece, the weight of a piece is still to give.
  if (l.unit === 'piece') open.add(l.key)
}
function chooseOwn(l: Line, f: OwnFood) {
  pickOwn(l, f)
  picking.delete(l.key)
}
function typeIt(l: Line, name: string) {
  Object.assign(l, { name, food: undefined, own_food: undefined, dirty: false, recopy: false })
  picking.delete(l.key)
  open.add(l.key)
}

/** The reference food's values per 100 g, fetched once when the line did not bring them. */
async function per100(l: Line) {
  if (!l.food) return undefined
  if (!l.food.per100) {
    try {
      l.food.per100 = await api.food(l.food.id)
    } catch (e) {
      message.value = errorMessage(e, `${l.food.name} n'est plus dans la table de référence.`)
      return undefined
    }
  }
  return l.food.per100
}
// Counting a reference food otherwise copies its values again for the new unit.
async function recount(l: Line) {
  if (!l.food) return false
  const p = await per100(l)
  if (!p) return false
  l.values = foodValues(p, l.unit, l.piece_grams)
  Object.assign(l, { dirty: false, recopy: true })
  return true
}
async function setUnit(l: Line, u: Unit) {
  const before = l.unit
  l.unit = u
  if (l.food) {
    // Without the food's values the old ones would be read in the new unit: keep the old unit.
    if (!(await recount(l))) l.unit = before
    return
  }
  // Typed values were for the other unit: they are to be given again.
  l.values = { kcal: '', protein: '', carbs: '', fat: '' }
  l.dirty = true
  open.add(l.key)
}
// "Reprendre les valeurs": copies the origin's current values (saved with the recipe).
async function retake(l: Line) {
  message.value = ''
  if (l.food) return recount(l)
  if (!l.own_food) return
  try {
    const f = (await api.ownFoods()).find((x) => x.id === l.own_food!.id)
    if (!f) return void (message.value = `${l.own_food.name} n'est plus dans tes aliments.`)
    if (f.unit !== l.unit) return void (message.value = `${f.name} n'est plus compté de la même façon : modifie les valeurs à la main.`)
    l.values = { kcal: f.kcal, protein: f.protein, carbs: f.carbs, fat: f.fat }
    Object.assign(l, { dirty: false, recopy: true })
  } catch (e) {
    message.value = errorMessage(e, 'Échec, réessaie.')
  }
}
const typed = (l: Line) => (l.dirty = true)
const show = (v: number | '') => (typeof v === 'number' ? Math.round(v * 10) / 10 : v)
const origin = (l: Line) =>
  l.food
    ? `Ciqual · ${l.food.name}${l.unit === 'piece' && typeof l.piece_grams === 'number' ? ` · ${fmt1(l.piece_grams)} g la pièce` : ''}`
    : l.own_food
      ? `Mes aliments · ${l.own_food.name}`
      : 'Valeurs saisies'
const FIELDS = [
  ['kcal', 'kcal'],
  ['protein', 'Protéines g'],
  ['carbs', 'Glucides g'],
  ['fat', 'Lipides g'],
] as const
</script>

<template>
  <div class="flex flex-col gap-3">
    <div v-for="(it, n) in lines" :key="it.key" class="flex flex-col gap-1">
      <div v-if="picking.has(it.key)" class="pickrow">
        <FoodPicker
          :aria-label="`Aliment de la ligne ${n + 1}`"
          @food="(f: Food) => chooseFood(it, f)"
          @own="(f: OwnFood) => chooseOwn(it, f)"
          @create="(name: string) => typeIt(it, name)"
        />
        <UButton color="neutral" variant="ghost" icon="i-iconoir-xmark" :aria-label="`Retirer la ligne ${n + 1}`" @click="remove(n)" />
      </div>
      <template v-else>
        <div class="itemrow">
          <UInput v-model="it.name" maxlength="80" :aria-label="`Nom de la ligne ${n + 1}`" class="w-full" />
          <UInput v-model="it.quantity" type="number" inputmode="decimal" min="0" step="1" :aria-label="`Quantité de ${it.name || `la ligne ${n + 1}`}`">
            <template #trailing><span class="text-xs text-muted">{{ unitLabel(it.unit) }}</span></template>
          </UInput>
          <UButton color="neutral" variant="ghost" icon="i-iconoir-xmark" :aria-label="`Retirer ${it.name || `la ligne ${n + 1}`}`" @click="remove(n)" />
        </div>
        <div class="flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-muted">
          <span>{{ origin(it) }}</span>
          <UBadge v-if="isEdited(it)" color="warning" variant="soft" size="sm">valeurs modifiées</UBadge>
          <UButton
            variant="link"
            size="xs"
            :icon="open.has(it.key) ? 'i-iconoir-nav-arrow-up' : 'i-iconoir-nav-arrow-down'"
            :aria-expanded="open.has(it.key)"
            :aria-label="`Valeurs de ${it.name}`"
            @click="open.has(it.key) ? open.delete(it.key) : open.add(it.key)"
          >
            Valeurs
          </UButton>
          <UButton v-if="it.food || it.own_food" variant="link" size="xs" icon="i-iconoir-refresh" :aria-label="`Reprendre les valeurs de ${it.name}`" @click="retake(it)">Reprendre les valeurs</UButton>
        </div>
        <div v-if="open.has(it.key)" class="valuesbox">
          <div class="flex flex-wrap gap-2">
            <USelect
              v-if="!it.own_food"
              :model-value="it.unit"
              :items="units"
              size="sm"
              :aria-label="`Compter ${it.name}`"
              @update:model-value="(u: Unit) => setUnit(it, u)"
            />
            <UInput
              v-if="it.food && it.unit === 'piece'"
              v-model="it.piece_grams"
              type="number"
              inputmode="decimal"
              min="0"
              size="sm"
              placeholder="poids"
              :aria-label="`Poids d'une pièce de ${it.name}`"
              class="w-32"
              @update:model-value="recount(it)"
            >
              <template #trailing><span class="text-xs text-muted">g / pièce</span></template>
            </UInput>
          </div>
          <p class="text-xs text-muted">Valeurs pour {{ perLabel(it.unit) }}</p>
          <div class="grid grid-cols-2 gap-2 sm:grid-cols-4">
            <UFormField v-for="[k, label] in FIELDS" :key="k" :label="label" size="sm">
              <UInput
                :model-value="show(it.values[k])"
                type="number"
                inputmode="decimal"
                min="0"
                step="0.1"
                size="sm"
                :aria-label="`${label} de ${it.name}`"
                class="w-full"
                @update:model-value="(v: number | '') => { it.values[k] = v; typed(it) }"
              />
            </UFormField>
          </div>
          <UCheckbox v-if="!it.food && !it.own_food" v-model="it.saveOwn" label="Ajouter à mes aliments" size="sm" />
        </div>
      </template>
    </div>
    <p v-if="message" class="text-sm text-warning" role="status">{{ message }}</p>
    <div class="flex flex-wrap gap-2">
      <UButton variant="soft" icon="i-iconoir-plus" @click="add">Ingrédient</UButton>
    </div>
  </div>
</template>
