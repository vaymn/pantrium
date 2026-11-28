<script setup lang="ts">
import Sheet from './Sheet.vue'
import { reactive, ref } from 'vue'
import { api, type Activity, type Meal } from '../api'
import { SLOTS, r0, r1 } from '../format'

export type Editing = { kind: 'meal'; item: Meal } | { kind: 'activity'; item: Activity }

const props = defineProps<{ editing: Editing }>()
const emit = defineEmits<{ close: []; saved: [] }>()

const isMeal = props.editing.kind === 'meal'
const src = props.editing.item
const f = reactive({
  name: src.name,
  note: src.note ?? '',
  kcal: r0(src.kcal),
  slot: isMeal ? (src as Meal).slot : 'lunch',
  protein: isMeal ? r1((src as Meal).protein) : 0,
  carbs: isMeal ? r1((src as Meal).carbs) : 0,
  fat: isMeal ? r1((src as Meal).fat) : 0,
  minutes: !isMeal ? ((src as Activity).minutes ?? null) : null,
})
const slotItems = SLOTS.map(([value, label]) => ({ value, label }))
const error = ref('')
const busy = ref(false)
const confirmDelete = ref(false)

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

// v-model on a cleared number input yields '' (and +'' would be 0): treat it as missing.
const isBlank = (v: unknown) => v === null || v === undefined || String(v).trim() === ''
const num = (v: unknown) => (isBlank(v) ? NaN : Number(v))
const valid = (v: number) => Number.isFinite(v) && v >= 0

function save() {
  if (isMeal) {
    const [kcal, protein, carbs, fat] = [f.kcal, f.protein, f.carbs, f.fat].map(num)
    if (![kcal, protein, carbs, fat].every(valid)) {
      error.value = 'Renseigne kcal, protéines, glucides et lipides (nombres positifs).'
      return
    }
    run(() => api.updateMeal(src.id, { name: f.name, slot: f.slot, kcal, protein, carbs, fat, note: f.note }))
  } else {
    const kcal = num(f.kcal)
    const minutes = isBlank(f.minutes) ? null : num(f.minutes)
    if (!valid(kcal) || (minutes !== null && !valid(minutes))) {
      error.value = 'La dépense et la durée doivent être des nombres positifs.'
      return
    }
    run(() => api.updateActivity(src.id, { name: f.name, kcal, minutes, note: f.note }))
  }
}

function remove() {
  if (!confirmDelete.value) {
    confirmDelete.value = true
    setTimeout(() => (confirmDelete.value = false), 3000)
    return
  }
  run(() => (isMeal ? api.deleteMeal(src.id) : api.deleteActivity(src.id)))
}
</script>

<template>
  <Sheet :title="isMeal ? 'Modifier le repas' : 'Modifier l\'activité'" @close="emit('close')" @submit="save">
    <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
      <UFormField :label="isMeal ? 'Nom' : 'Activité'"><UInput v-model="f.name" maxlength="80" class="w-full" /></UFormField>
      <UFormField v-if="isMeal" label="Moment"><USelect v-model="f.slot" :items="slotItems" class="w-full" /></UFormField>
      <UFormField v-else label="Durée (min)"><UInput v-model="f.minutes" type="number" inputmode="numeric" min="0" class="w-full" /></UFormField>
    </div>
    <template v-if="isMeal">
      <div class="grid grid-cols-2 gap-3 sm:grid-cols-4">
        <UFormField label="kcal"><UInput v-model="f.kcal" type="number" inputmode="numeric" min="0" class="w-full" /></UFormField>
        <UFormField label="Protéines g"><UInput v-model="f.protein" type="number" inputmode="decimal" min="0" step="0.1" class="w-full" /></UFormField>
        <UFormField label="Glucides g"><UInput v-model="f.carbs" type="number" inputmode="decimal" min="0" step="0.1" class="w-full" /></UFormField>
        <UFormField label="Lipides g"><UInput v-model="f.fat" type="number" inputmode="decimal" min="0" step="0.1" class="w-full" /></UFormField>
      </div>
    </template>
    <UFormField v-else label="Dépense estimée (kcal)"><UInput v-model="f.kcal" type="number" inputmode="numeric" min="0" class="w-full" /></UFormField>
    <UFormField label="Note (hypothèse d'estimation)"><UTextarea v-model="f.note" autoresize class="w-full" /></UFormField>
    <UAlert v-if="error" color="error" variant="soft" :title="error" icon="i-iconoir-warning-circle" />
    <template #actions="{ form }">
      <UButton color="error" variant="soft" icon="i-iconoir-trash" :loading="busy" @click="remove">{{ confirmDelete ? 'Confirmer' : 'Supprimer' }}</UButton>
      <UButton type="submit" :form="form" :loading="busy">Enregistrer</UButton>
    </template>
  </Sheet>
</template>
