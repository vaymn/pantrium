<script setup lang="ts">
// A weigh-in: one per day, a second one replaces it.
import Sheet from './Sheet.vue'
import { reactive, ref } from 'vue'
import { api } from '../api'
import { num } from '../numbers'

const props = defineProps<{ day: string; kg?: number | null }>()
const emit = defineEmits<{ close: []; saved: [] }>()

const f = reactive({ day: props.day, kg: (props.kg ?? '') as number | '', note: '' })
const error = ref('')
const busy = ref(false)

async function save() {
  const kg = num(f.kg)
  if (!(kg >= 20 && kg <= 400)) return void (error.value = 'Indique ton poids en kg.')
  busy.value = true
  error.value = ''
  try {
    await api.logWeight({ day: f.day, kg, note: f.note.trim() || null })
    emit('saved')
  } catch (e) {
    error.value = e instanceof Error ? e.message : 'Échec, réessaie.'
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <Sheet title="Noter mon poids" description="Une pesée par jour, idéalement le matin. C'est la tendance sur 7 jours qui compte : le poids d'un jour varie avec l'eau." @close="emit('close')" @submit="save">
    <div class="grid grid-cols-2 gap-3">
      <UFormField label="Jour"><UInput v-model="f.day" type="date" class="w-full" /></UFormField>
      <UFormField label="Poids (kg)"><UInput v-model="f.kg" type="number" inputmode="decimal" step="0.1" class="w-full" /></UFormField>
    </div>
    <UFormField label="Note" hint="facultatif"><UInput v-model="f.note" placeholder="ex. le matin à jeun" class="w-full" /></UFormField>
    <UAlert v-if="error" color="error" variant="soft" :title="error" icon="i-iconoir-warning-circle" />
    <template #actions="{ form }">
      <UButton type="submit" :form="form" :loading="busy">Enregistrer</UButton>
    </template>
  </Sheet>
</template>
