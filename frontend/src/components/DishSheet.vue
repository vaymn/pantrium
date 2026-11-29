<script setup lang="ts">
import Sheet from './Sheet.vue'
import { computed, reactive, ref } from 'vue'
import { api, type Dish, type DishKind, type Slot } from '../api'
import { fmt, fmt1, r1, SLOTS } from '../format'

const props = defineProps<{ dish: Dish | null }>()
const emit = defineEmits<{ close: []; saved: [] }>()

const editing = props.dish
const f = reactive({
  kind: (editing?.kind ?? 'batch') as DishKind,
  name: editing?.name ?? '',
  description: editing?.description ?? '',
  default_slot: (editing?.default_slot ?? '') as Slot | '',
  portions: editing?.portions ?? 4,
  portions_left: editing?.portions_left ?? 0,
  macros_for: 'total' as 'total' | 'portion',
  kcal: editing ? r1(editing.kcal) : ('' as number | ''),
  protein: editing ? r1(editing.protein) : ('' as number | ''),
  carbs: editing ? r1(editing.carbs) : ('' as number | ''),
  fat: editing ? r1(editing.fat) : ('' as number | ''),
})
// Select items cannot carry an empty value: 'none' stands for "no usual slot".
const slotItems = [{ value: 'none', label: 'Aucun' }, ...SLOTS.map(([value, label]) => ({ value, label }))]
const slotModel = computed({
  get: () => f.default_slot || 'none',
  set: (v: string) => (f.default_slot = v === 'none' ? '' : (v as Slot)),
})
const kindItems = [
  { value: 'batch', label: 'Meal prep', description: 'Des portions à décompter' },
  { value: 'recurring', label: 'Récurrent', description: 'Je le refais souvent, pas de compteur' },
]
const forItems = [{ value: 'total', label: 'Tout le plat' }, { value: 'portion', label: 'Une portion' }]
const error = ref('')
const busy = ref(false)
const confirmDelete = ref(false)

const batch = computed(() => f.kind === 'batch')
// New batch dishes are entered for the whole pot by default; edits are always per portion.
const perTotal = computed(() => !editing && batch.value && f.macros_for === 'total')

const isBlank = (v: unknown) => v === null || v === undefined || String(v).trim() === ''
const num = (v: unknown) => (isBlank(v) ? NaN : Number(v))
const valid = (v: number) => Number.isFinite(v) && v >= 0

const perPortion = computed(() => {
  const div = perTotal.value ? num(f.portions) : 1
  const k = num(f.kcal) / div
  return perTotal.value && valid(k) && div > 0
    ? `Par portion : ${fmt(k)} kcal · P ${fmt1(num(f.protein) / div)} g · G ${fmt1(num(f.carbs) / div)} g · L ${fmt1(num(f.fat) / div)} g`
    : ''
})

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
  const [kcal, protein, carbs, fat] = [f.kcal, f.protein, f.carbs, f.fat].map(num)
  if (![kcal, protein, carbs, fat].every(valid)) {
    error.value = 'Renseigne kcal, protéines, glucides et lipides (nombres positifs).'
    return
  }
  const portions = num(f.portions)
  if (batch.value && !(portions > 0)) {
    error.value = 'Indique le nombre de portions.'
    return
  }
  const default_slot = f.default_slot || null
  if (editing) {
    // Only send the stock fields the user changed: the agent may have eaten portions
    // since this sheet was opened, and the server keeps the current stock otherwise.
    const stock: { portions?: number; portions_left?: number } = {}
    if (batch.value) {
      if (portions !== editing.portions) stock.portions = portions
      if (num(f.portions_left) !== editing.portions_left) {
        const left = num(f.portions_left)
        if (!valid(left) || left > portions) {
          error.value = 'Les portions restantes doivent être entre 0 et le nombre de portions.'
          return
        }
        stock.portions_left = left
      }
    }
    // Macros are shown rounded; resend only edited ones so unrounded per-portion values survive.
    const macros: { kcal?: number; protein?: number; carbs?: number; fat?: number } = {}
    if (kcal !== r1(editing.kcal)) macros.kcal = kcal
    if (protein !== r1(editing.protein)) macros.protein = protein
    if (carbs !== r1(editing.carbs)) macros.carbs = carbs
    if (fat !== r1(editing.fat)) macros.fat = fat
    run(() => api.updateDish(editing.id, { name: f.name, description: f.description, default_slot, ...macros, ...stock }))
  } else {
    run(() =>
      api.createDish({
        kind: f.kind, name: f.name, description: f.description, default_slot, kcal, protein, carbs, fat,
        ...(batch.value ? { portions, macros_for: f.macros_for } : {}),
      }),
    )
  }
}

function remove() {
  if (!editing) return
  if (!confirmDelete.value) {
    confirmDelete.value = true
    setTimeout(() => (confirmDelete.value = false), 3000)
    return
  }
  run(() => api.deleteDish(editing.id))
}
</script>

<template>
  <Sheet :title="editing ? 'Modifier le plat' : 'Nouveau plat'" @close="emit('close')" @submit="save">
    <UFormField v-if="!editing" label="Type de plat">
      <URadioGroup v-model="f.kind" :items="kindItems" variant="card" orientation="vertical" />
    </UFormField>
    <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
      <UFormField label="Nom du plat"><UInput v-model="f.name" maxlength="80" :placeholder="batch ? 'ex. Chili con carne' : 'ex. Porridge du matin'" class="w-full" /></UFormField>
      <UFormField label="Moment habituel"><USelect v-model="slotModel" :items="slotItems" class="w-full" /></UFormField>
    </div>
    <div v-if="batch" class="grid grid-cols-1 gap-3 sm:grid-cols-2">
      <UFormField label="Nombre de portions"><UInput v-model="f.portions" type="number" inputmode="decimal" min="0.5" step="0.5" class="w-full" /></UFormField>
      <UFormField v-if="editing" label="Portions restantes"><UInput v-model="f.portions_left" type="number" inputmode="decimal" min="0" step="0.5" class="w-full" /></UFormField>
      <UFormField v-else label="Les valeurs sont pour"><USelect v-model="f.macros_for" :items="forItems" class="w-full" /></UFormField>
    </div>
    <UFormField :label="batch ? 'Ingrédients (pour tout le plat)' : 'Ce que contient une portion'"><UTextarea v-model="f.description" autoresize class="w-full" /></UFormField>
    <p class="text-sm text-muted">{{ perTotal ? 'Valeurs pour tout le plat :' : 'Valeurs pour une portion :' }}</p>
    <div class="grid grid-cols-2 gap-3 sm:grid-cols-4">
      <UFormField label="kcal"><UInput v-model="f.kcal" type="number" inputmode="numeric" min="0" class="w-full" /></UFormField>
      <UFormField label="Protéines g"><UInput v-model="f.protein" type="number" inputmode="decimal" min="0" step="0.1" class="w-full" /></UFormField>
      <UFormField label="Glucides g"><UInput v-model="f.carbs" type="number" inputmode="decimal" min="0" step="0.1" class="w-full" /></UFormField>
      <UFormField label="Lipides g"><UInput v-model="f.fat" type="number" inputmode="decimal" min="0" step="0.1" class="w-full" /></UFormField>
    </div>
    <p v-if="perPortion" class="text-sm text-muted num">{{ perPortion }}</p>
    <UAlert v-if="error" color="error" variant="soft" :title="error" icon="i-iconoir-warning-circle" />
    <template #actions="{ form }">
      <UButton v-if="editing" color="error" variant="soft" icon="i-iconoir-trash" :loading="busy" @click="remove">{{ confirmDelete ? 'Confirmer' : 'Supprimer' }}</UButton>
      <UButton type="submit" :form="form" :loading="busy">Enregistrer le plat</UButton>
    </template>
  </Sheet>
</template>
