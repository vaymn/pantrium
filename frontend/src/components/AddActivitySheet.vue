<script setup lang="ts">
import { reactive, ref } from 'vue'
import { api } from '../api'
import { isBlank, num, valid } from '../numbers'

const props = defineProps<{ day: string }>()
const emit = defineEmits<{ close: []; saved: [] }>()

const f = reactive({ name: '', minutes: '' as number | '', kcal: '' as number | '', note: '' })
const error = ref('')
const busy = ref(false)

async function save() {
  const kcal = num(f.kcal)
  const minutes = isBlank(f.minutes) ? null : num(f.minutes)
  if (!f.name.trim()) return void (error.value = "Donne un nom à l'activité.")
  if (!valid(kcal) || (minutes !== null && !valid(minutes))) return void (error.value = 'La dépense et la durée doivent être des nombres positifs.')
  busy.value = true
  error.value = ''
  try {
    await api.createActivity({ day: props.day, name: f.name, minutes, kcal, note: f.note || null })
    emit('saved')
  } catch (e) {
    error.value = e instanceof Error ? e.message : 'Échec, réessaie.'
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <div class="scrim" @click.self="emit('close')">
    <form class="sheet" novalidate @submit.prevent="save">
      <div class="sheet-head">
        <h2>Ajouter une activité</h2>
        <button type="button" class="iconbtn" aria-label="Fermer" @click="emit('close')">×</button>
      </div>
      <div class="grid2">
        <div class="field"><label for="aName">Activité</label><input id="aName" v-model="f.name" maxlength="80" placeholder="ex. Vélo" /></div>
        <div class="field"><label for="aMin">Durée (min)</label><input id="aMin" v-model="f.minutes" type="number" inputmode="numeric" min="0" /></div>
      </div>
      <div class="field"><label for="aKcal">Dépense en plus d'une journée normale (kcal)</label><input id="aKcal" v-model="f.kcal" type="number" inputmode="numeric" min="0" /></div>
      <p class="hint">Plutôt dans le bas de la fourchette : la moitié s'ajoute à l'objectif du jour (400 kcal au plus).</p>
      <div class="field"><label for="aNote">Note</label><input id="aNote" v-model="f.note" /></div>
      <p v-if="error" class="hint err">{{ error }}</p>
      <div class="actions"><button type="submit" class="btn primary" :disabled="busy">Enregistrer</button></div>
    </form>
  </div>
</template>
