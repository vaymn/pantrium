<script setup lang="ts">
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
  <div class="scrim" @click.self="emit('close')" @keydown.esc="emit('close')">
    <form class="sheet" novalidate @submit.prevent="save">
      <div class="sheet-head">
        <h2>{{ isMeal ? 'Modifier le repas' : "Modifier l'activité" }}</h2>
        <button type="button" class="iconbtn" aria-label="Fermer" @click="emit('close')">×</button>
      </div>
      <div class="grid2">
        <div class="field"><label for="eName">{{ isMeal ? 'Nom' : 'Activité' }}</label><input id="eName" v-model="f.name" maxlength="80" /></div>
        <div v-if="isMeal" class="field">
          <label for="eSlot">Moment</label>
          <select id="eSlot" v-model="f.slot"><option v-for="[k, l] in SLOTS" :key="k" :value="k">{{ l }}</option></select>
        </div>
        <div v-else class="field"><label for="eMin">Durée (min)</label><input id="eMin" v-model="f.minutes" type="number" inputmode="numeric" min="0" /></div>
      </div>
      <div v-if="isMeal" class="grid4">
        <div class="field"><label for="eKcal">kcal</label><input id="eKcal" v-model="f.kcal" type="number" inputmode="numeric" min="0" /></div>
        <div class="field"><label for="eP">Protéines g</label><input id="eP" v-model="f.protein" type="number" inputmode="decimal" min="0" step="0.1" /></div>
        <div class="field"><label for="eG">Glucides g</label><input id="eG" v-model="f.carbs" type="number" inputmode="decimal" min="0" step="0.1" /></div>
        <div class="field"><label for="eL">Lipides g</label><input id="eL" v-model="f.fat" type="number" inputmode="decimal" min="0" step="0.1" /></div>
      </div>
      <div v-else class="field"><label for="eKcalA">Dépense estimée (kcal)</label><input id="eKcalA" v-model="f.kcal" type="number" inputmode="numeric" min="0" /></div>
      <div class="field"><label for="eNote">Note (hypothèse d'estimation)</label><textarea id="eNote" v-model="f.note" /></div>
      <p v-if="error" class="hint err">{{ error }}</p>
      <div class="actions">
        <button type="button" class="btn danger" :disabled="busy" @click="remove">{{ confirmDelete ? 'Confirmer' : 'Supprimer' }}</button>
        <button type="submit" class="btn primary" :disabled="busy">Enregistrer</button>
      </div>
    </form>
  </div>
</template>
