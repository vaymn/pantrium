<script setup lang="ts">
// Onboarding questionnaire (#119): one question per screen, then the proposed goals with the
// whole computation, compared to the current goals, adjustable before saving. Nothing changes
// until "Enregistrer". The method lives in pantrium_core::profile (see issue #119); the form's
// rules in `onboarding.ts`.
import { computed, onMounted, reactive, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { useToast } from '@nuxt/ui/composables/useToast'
import { api, errorMessage, type Estimate, type Goals } from '../api'
import { fmt1, today } from '../format'
import { num, valid } from '../numbers'
import { changed } from '../composables/revision'
import { useSubmit } from '../composables/submit'
import OnboardingResult from '../components/OnboardingResult.vue'
import {
  aimItems, bodyItems, checkStep, conditionItems, fromAnswers, kindItems, newDraft, paces, sexItems, sportItems, stepOf, steps, toAnswers, walkingItems, workItems,
} from '../onboarding'

const router = useRouter()
const toast = useToast()

const year = Number(today().slice(0, 4))
const a = reactive(newDraft())
const current = ref<Goals | null>(null)
const known = ref(false) // answers existed: a new pass
const loading = ref(true)
const { busy, error, run } = useSubmit("Échec de l'enregistrement.")

onMounted(async () => {
  try {
    const [p, g] = await Promise.all([api.profile(), api.goals()])
    current.value = g
    if (p.answers) {
      known.value = true
      Object.assign(a, fromAnswers(p.answers))
    }
    // The weight of the goals is the latest one.
    if (g.weight_kg) a.weight_kg = g.weight_kg
  } catch (e) {
    error.value = errorMessage(e)
  } finally {
    loading.value = false
  }
})

const paceItems = computed(() => paces(a.aim).map((v) => ({ value: v, label: `${fmt1(v)} kg / semaine` })))
// A pace that does not fit the new aim goes back to its default; a saved one is kept.
watch(() => a.aim, (aim) => {
  if (!paces(aim).includes(a.pace_kg_week)) a.pace_kg_week = aim === 'gain' ? 0.25 : 0.5
})

const step = ref(0)
const result = computed(() => step.value === steps.length - 1)

const estimate = ref<Estimate | null>(null)
let latest = 0
// The goals to save: the proposal, editable.
const f = reactive({ kcal: '' as number | '', protein: '' as number | '', carbs: '' as number | '', fat: '' as number | '' })
// Not through `run`: a newer computation (adjustment clicked again) must replace a pending one.
async function compute() {
  const ans = toAnswers(a, year)
  if (typeof ans === 'string') {
    error.value = ans
    step.value = stepOf(ans, step.value)
    return false
  }
  busy.value = true
  const req = ++latest
  try {
    const e = await api.estimate(ans)
    if (req !== latest) return false
    estimate.value = e
    Object.assign(f, { kcal: e.kcal, protein: e.protein, carbs: e.carbs, fat: e.fat })
    error.value = ''
    return true
  } catch (e) {
    if (req === latest) error.value = errorMessage(e, 'Échec du calcul.')
    return false
  } finally {
    if (req === latest) busy.value = false
  }
}

async function next() {
  error.value = checkStep(step.value, a, year) ?? ''
  if (error.value) return
  if (step.value === steps.length - 2 && !(await compute())) return
  step.value++
}
function back() {
  error.value = ''
  if (step.value > 0) step.value--
}
async function adjust(delta: number) {
  a.adjust_pct = Math.max(-20, Math.min(20, a.adjust_pct + delta))
  await compute()
}

function addSport() {
  a.sports.push({ kind: 'running', sessions_per_week: 2, minutes: 45 })
}

async function save() {
  const ans = toAnswers(a, year)
  const vals = [f.kcal, f.protein, f.carbs, f.fat].map(num)
  if (typeof ans === 'string') return void (error.value = ans)
  if (!vals.every(valid)) return void (error.value = 'Renseigne les quatre objectifs.')
  const [kcal, protein, carbs, fat] = vals as number[]
  await run(
    () => api.applyProfile({ answers: ans, kcal, protein, carbs, fat }),
    () => {
      toast.add({ title: 'Objectifs enregistrés', icon: 'i-iconoir-check-circle', color: 'success' })
      changed()
      router.push('/jour')
    },
  )
}
async function later() {
  try {
    await api.dismissProfile()
  } catch {
    // Not offered again on this device anyway: the banner is gone until reload.
  }
  changed()
  router.push('/jour')
}
</script>

<template>
  <section class="mx-auto flex w-full max-w-xl flex-col gap-4">
    <div class="flex items-center justify-between gap-3">
      <h1 class="text-xl font-extrabold text-highlighted">{{ known ? 'Refaire le questionnaire' : 'Calculer mes objectifs' }}</h1>
      <UButton variant="ghost" color="neutral" @click="known ? router.push('/jour') : later()">{{ known ? 'Annuler' : 'Plus tard' }}</UButton>
    </div>
    <UProgress :model-value="step" :max="steps.length - 1" size="sm" :aria-label="`Étape ${step + 1} sur ${steps.length}`" />
    <p class="text-sm text-muted">Étape {{ step + 1 }} / {{ steps.length }} · {{ steps[step] }}</p>

    <UCard v-if="loading"><p class="text-sm text-muted">Chargement…</p></UCard>
    <form v-else class="flex flex-col gap-4" @submit.prevent="result ? save() : next()">
      <UCard>
        <!-- 1. About you -->
        <div v-if="step === 0" class="flex flex-col gap-4">
          <p class="text-sm text-muted">Quelques questions pour estimer ta dépense et te proposer des objectifs. Rien n'est modifié avant la fin.</p>
          <UFormField label="Sexe" hint="pour la formule">
            <URadioGroup v-model="a.sex" :items="sexItems" variant="card" orientation="vertical" />
          </UFormField>
          <div class="grid grid-cols-3 gap-3">
            <UFormField label="Année de naissance"><UInput v-model="a.birth_year" type="number" inputmode="numeric" placeholder="1990" class="w-full" /></UFormField>
            <UFormField label="Taille (cm)"><UInput v-model="a.height_cm" type="number" inputmode="numeric" placeholder="175" class="w-full" /></UFormField>
            <UFormField label="Poids (kg)"><UInput v-model="a.weight_kg" type="number" inputmode="decimal" step="0.1" placeholder="75" class="w-full" /></UFormField>
          </div>
        </div>

        <!-- 2. Body shape -->
        <div v-else-if="step === 1" class="flex flex-col gap-4">
          <UFormField label="Comment décrirais-tu ta silhouette, honnêtement ?" description="Ça corrige l'estimation pour une personne très musclée, ou avec beaucoup de masse grasse.">
            <URadioGroup v-model="a.body" :items="bodyItems" variant="card" orientation="vertical" />
          </UFormField>
          <UFormField label="Masse grasse mesurée (%)" hint="facultatif" description="Balance, DXA… remplace la silhouette.">
            <UInput v-model="a.body_fat_pct" type="number" inputmode="decimal" step="0.1" class="w-32" />
          </UFormField>
        </div>

        <!-- 3. Work and daily life -->
        <div v-else-if="step === 2" class="flex flex-col gap-4">
          <UFormField label="Au travail, tu es surtout…" description="Sans compter le sport.">
            <URadioGroup v-model="a.work" :items="workItems" variant="card" orientation="vertical" />
          </UFormField>
          <UFormField label="En dehors du travail, tu marches…">
            <URadioGroup v-model="a.walking" :items="walkingItems" variant="card" orientation="vertical" />
          </UFormField>
        </div>

        <!-- 4. Sport -->
        <div v-else-if="step === 3" class="flex flex-col gap-4">
          <UFormField label="Ton sport">
            <URadioGroup v-model="a.logs_sport" :items="sportItems" variant="card" orientation="vertical" />
          </UFormField>
          <template v-if="!a.logs_sport">
            <p class="text-sm text-muted">Ton sport habituel, en moyenne :</p>
            <div v-for="(s, n) in a.sports" :key="n" class="sportrow">
              <USelect v-model="s.kind" :items="kindItems" :aria-label="`Sport ${n + 1}`" class="w-full" />
              <UInput v-model="s.sessions_per_week" type="number" inputmode="decimal" :aria-label="`Séances par semaine, sport ${n + 1}`" class="w-full"><template #trailing><span class="text-xs text-muted">/ sem</span></template></UInput>
              <UInput v-model="s.minutes" type="number" inputmode="numeric" :aria-label="`Minutes par séance, sport ${n + 1}`" class="w-full"><template #trailing><span class="text-xs text-muted">min</span></template></UInput>
              <UButton color="neutral" variant="ghost" icon="i-iconoir-xmark" :aria-label="`Retirer le sport ${n + 1}`" @click="a.sports.splice(n, 1)" />
            </div>
            <UButton variant="soft" icon="i-iconoir-plus" class="self-start" @click="addSport">Ajouter un sport</UButton>
          </template>
        </div>

        <!-- 5. Aim -->
        <div v-else-if="step === 4" class="flex flex-col gap-4">
          <UFormField label="Ton but">
            <URadioGroup v-model="a.aim" :items="aimItems" variant="card" orientation="vertical" />
          </UFormField>
          <UFormField v-if="a.aim !== 'maintain'" label="Rythme" :description="a.aim === 'lose' ? 'Au plus 1 % de ton poids par semaine.' : 'Au plus 0,5 % de ton poids par semaine.'">
            <URadioGroup v-model="a.pace_kg_week" :items="paceItems" variant="card" orientation="vertical" />
          </UFormField>
        </div>

        <!-- 6. Health -->
        <div v-else-if="step === 5" class="flex flex-col gap-4">
          <UFormField label="Une de ces situations te concerne ?" description="Facultatif. Certaines changent ce qui est proposé (pas de perte de poids, protéines limitées).">
            <UCheckboxGroup v-model="a.conditions" :items="conditionItems" variant="card" />
          </UFormField>
        </div>

        <!-- 7. Result -->
        <OnboardingResult v-else-if="estimate" v-model:goals="f" :estimate="estimate" :current="current" :work="a.work" :adjust-pct="a.adjust_pct" :busy="busy" @adjust="adjust" />
      </UCard>

      <UAlert v-if="error" color="error" variant="soft" :title="error" icon="i-iconoir-warning-circle" />
      <div class="flex justify-between gap-2">
        <UButton variant="soft" color="neutral" icon="i-iconoir-nav-arrow-left" :disabled="step === 0" @click="back">Précédent</UButton>
        <UButton v-if="!result" type="submit" trailing-icon="i-iconoir-nav-arrow-right" :loading="busy">{{ step === steps.length - 2 ? 'Voir le résultat' : 'Suivant' }}</UButton>
        <UButton v-else type="submit" icon="i-iconoir-check" :loading="busy">Enregistrer</UButton>
      </div>
    </form>
  </section>
</template>
