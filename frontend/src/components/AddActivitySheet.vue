<script setup lang="ts">
import Sheet from './Sheet.vue'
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
  <Sheet title="Ajouter une activité" description="Plutôt dans le bas de la fourchette : la moitié s'ajoute à l'objectif du jour (400 kcal au plus)." @close="emit('close')" @submit="save">
    <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
      <UFormField label="Activité"><UInput v-model="f.name" maxlength="80" placeholder="ex. Vélo" class="w-full" /></UFormField>
      <UFormField label="Durée (min)"><UInput v-model="f.minutes" type="number" inputmode="numeric" min="0" class="w-full" /></UFormField>
    </div>
    <UFormField label="Dépense en plus d'une journée normale (kcal)"><UInput v-model="f.kcal" type="number" inputmode="numeric" min="0" class="w-full" /></UFormField>
    <UFormField label="Note"><UInput v-model="f.note" class="w-full" /></UFormField>
    <UAlert v-if="error" color="error" variant="soft" :title="error" icon="i-iconoir-warning-circle" />
    <template #actions="{ form }">
      <UButton type="submit" :form="form" :loading="busy">Enregistrer</UButton>
    </template>
  </Sheet>
</template>
