<script setup lang="ts">
// Body measurements of a day (#186), in cm. Logging a day that already has an entry edits it:
// only the fields changed are sent (an emptied one is cleared), the others are kept. The latest
// entry before that day shows as placeholders, a reference never saved as new values.
import Sheet from './Sheet.vue'
import { computed, reactive, ref, watch } from 'vue'
import { api, type Measurement, type MeasurementInput } from '../api'
import { useDeleteConfirm, useSubmit } from '../composables/submit'
import { addDays, fmt1, parse } from '../format'
import { bodyFat, circumferences, measures, type MeasureKey } from '../measurements'
import { dec, isBlank } from '../numbers'

const props = defineProps<{ day: string; entry?: Measurement | null }>()
const emit = defineEmits<{ close: []; saved: [] }>()

// The entry being edited (given, or found for the chosen day) and the reference shown.
const current = ref<Measurement | null>(props.entry ?? null)
const reference = ref<Measurement | null>(null)
const f = reactive({
  day: props.day,
  note: props.entry?.note ?? '',
  values: Object.fromEntries(measures.map((m) => [m.key, props.entry?.[m.key] != null ? fmt1(props.entry[m.key]!) : ''])) as Record<MeasureKey, string>,
})
const { busy, error, run } = useSubmit()
const { armed, confirm } = useDeleteConfirm()

// For the chosen day (again when a new entry's day changes): its own entry, opened for editing,
// and the one before as the reference. The fields stay disabled until then, so nothing typed is
// overwritten; only the latest request applies.
const loading = ref(true)
let latest = 0
watch(
  () => f.day,
  async (day) => {
    const req = ++latest
    loading.value = true
    try {
      const list = day ? await api.measurements(addDays(day, -730), day) : []
      if (req !== latest) return
      const own = list.at(-1)?.day === day ? list.pop()! : null
      reference.value = list.at(-1) ?? null
      if (!props.entry) {
        current.value = own
        f.note = own?.note ?? ''
        for (const m of measures) f.values[m.key] = own?.[m.key] != null ? fmt1(own[m.key]!) : ''
      }
    } catch {
      // Only a reference: the form works without it.
      if (req === latest) reference.value = null
    } finally {
      if (req === latest) loading.value = false
    }
  },
  { immediate: true },
)

const placeholder = (k: MeasureKey) => {
  const v = reference.value?.[k]
  return v != null ? fmt1(v) : ''
}
const since = computed(() => reference.value && parse(reference.value.day).toLocaleDateString('fr-FR', { day: 'numeric', month: 'long' }))

async function save() {
  const body: MeasurementInput = { day: f.day }
  for (const m of measures) {
    const before = current.value?.[m.key] ?? null
    const typed = f.values[m.key]
    if (isBlank(typed)) {
      if (before !== null) body[m.key] = null
      continue
    }
    const v = dec(typed)
    if (!(v >= m.min && v <= m.max)) return void (error.value = `${m.label} : entre ${m.min} et ${m.max} ${m.unit}.`)
    if (Math.round(v * 10) !== Math.round((before ?? NaN) * 10)) body[m.key] = v
  }
  const note = f.note.trim()
  if (note !== (current.value?.note ?? '')) body.note = note || null
  if (measures.every((m) => isBlank(f.values[m.key]))) return void (error.value = current.value ? 'Indique au moins une mesure (ou supprime le relevé).' : 'Indique au moins une mesure.')
  if (Object.keys(body).length === 1) return emit('close')
  await run(() => api.logMeasurements(body), () => emit('saved'))
}
const remove = () => confirm(() => run(() => api.deleteMeasurements(current.value!.day), () => emit('saved')))
</script>

<template>
  <Sheet
    :title="current ? 'Modifier mes mensurations' : 'Noter mes mensurations'"
    description="Toutes facultatives. Mesure toujours dans les mêmes conditions, idéalement le matin, pour pouvoir comparer."
    @close="emit('close')"
    @submit="save"
  >
    <UFormField label="Jour"><UInput v-model="f.day" type="date" :disabled="!!props.entry" class="w-full" /></UFormField>
    <UFormField :label="`${bodyFat.label} (%)`" hint="balance impédancemètre…" class="border-b border-default pb-4">
      <UInput v-model="f.values.body_fat_pct" :disabled="loading" inputmode="decimal" :placeholder="placeholder('body_fat_pct')" class="w-full sm:w-1/2" :ui="{ trailing: 'pe-3' }">
        <template #trailing><span class="text-xs text-muted">%</span></template>
      </UInput>
    </UFormField>
    <p class="text-sm text-muted">
      En cm. Tour de taille au nombril, ventre relâché ; poitrine à hauteur des mamelons ; cou sous la pomme d’Adam ; le reste au plus large, muscles relâchés.
      <template v-if="reference">En grisé : ton relevé du {{ since }}.</template>
    </p>
    <div class="grid grid-cols-2 gap-3">
      <UFormField v-for="m in circumferences" :key="m.key" :label="m.label">
        <UInput v-model="f.values[m.key]" :disabled="loading" inputmode="decimal" :placeholder="placeholder(m.key)" class="w-full" :ui="{ trailing: 'pe-3' }">
          <template #trailing><span class="text-xs text-muted">cm</span></template>
        </UInput>
      </UFormField>
    </div>
    <UFormField label="Note" hint="facultatif"><UInput v-model="f.note" :disabled="loading" placeholder="ex. le matin, à jeun" class="w-full" /></UFormField>
    <UAlert v-if="error" color="error" variant="soft" :title="error" icon="i-iconoir-warning-circle" />
    <template #actions="{ form }">
      <UButton v-if="current" color="error" variant="soft" icon="i-iconoir-trash" class="me-auto" :loading="busy && armed" @click="remove">{{ armed ? 'Confirmer' : 'Supprimer' }}</UButton>
      <UButton type="submit" :form="form" :disabled="loading" :loading="busy && !armed">Enregistrer</UButton>
    </template>
  </Sheet>
</template>
