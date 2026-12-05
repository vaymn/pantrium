<script setup lang="ts">
// Profile (#139, #140): name, measurements, goals and password.
import { onMounted, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { api, type Goals } from '../../api'
import { changed, revision } from '../../composables/revision'
import { useSheet } from '../../composables/sheets'
import { fmt } from '../../format'
import GoalsSheet from '../../sheets/GoalsSheet.vue'
import IdentityCard from './IdentityCard.vue'
import MeasurementsCard from './MeasurementsCard.vue'
import PasswordCard from './PasswordCard.vue'

const router = useRouter()
const goals = ref<Goals | null>(null)
const error = ref('')
async function load() {
  try {
    goals.value = await api.goals()
    error.value = ''
  } catch (e) {
    error.value = e instanceof Error ? e.message : 'Échec du chargement.'
  }
}
onMounted(load)
watch(revision, load)

const editing = useSheet(false)
function questionnaire() {
  editing.value = false
  router.push('/objectifs/questionnaire')
}
</script>

<template>
  <IdentityCard />
  <MeasurementsCard />
  <UCard>
    <template #header><h2 class="font-bold text-highlighted">Objectifs</h2></template>
    <div class="flex flex-col gap-4">
      <dl v-if="goals" class="grid grid-cols-2 gap-3 sm:grid-cols-4">
        <div><dt class="text-sm text-muted">Calories</dt><dd class="font-bold text-highlighted num">{{ fmt(goals.kcal) }} kcal</dd></div>
        <div><dt class="text-sm text-muted">Protéines</dt><dd class="font-bold text-highlighted num">{{ fmt(goals.protein) }} g</dd></div>
        <div><dt class="text-sm text-muted">Glucides</dt><dd class="font-bold text-highlighted num">{{ fmt(goals.carbs) }} g</dd></div>
        <div><dt class="text-sm text-muted">Lipides</dt><dd class="font-bold text-highlighted num">{{ fmt(goals.fat) }} g</dd></div>
      </dl>
      <UAlert v-if="error" color="error" variant="soft" :title="error" icon="i-iconoir-warning-circle" />
      <div class="flex flex-wrap gap-2">
        <UButton variant="soft" icon="i-iconoir-edit-pencil" @click="editing = true">Modifier</UButton>
        <UButton variant="ghost" icon="i-iconoir-list" @click="questionnaire">Refaire le questionnaire</UButton>
      </div>
    </div>
  </UCard>
  <PasswordCard />
  <GoalsSheet v-if="editing" @close="editing = false" @saved="editing = false; changed()" @questionnaire="questionnaire" />
</template>
