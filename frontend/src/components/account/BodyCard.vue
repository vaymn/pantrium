<script setup lang="ts">
// Body profile (#140): the questionnaire's answers about the body, edited without redoing it.
// Saving keeps the goals; a recalculation is then proposed and only applied on request. The
// weight is the weigh-in trend, changed by logging a weigh-in (one source for the weight). Body
// measurements (waist, hips…, #186) are another thing, followed in the History.
import { computed, onMounted, reactive, ref, watch } from 'vue'
import { useToast } from '@nuxt/ui/composables/useToast'
import { api, type Answers, type Estimate, type Goals, type Measurement } from '../../api'
import { changed, revision } from '../../composables/revision'
import { useSheet } from '../../composables/sheets'
import { now } from '../../composables/today'
import { addDays, fmt, fmt1, parse } from '../../format'
import { num, valid } from '../../numbers'
import { bodyItems, sexItems } from '../../onboarding'
import WeightSheet from '../../sheets/WeightSheet.vue'

const toast = useToast()
const answers = ref<Answers | null>(null)
const goals = ref<Goals | null>(null)
const loaded = ref(false)
const error = ref('')
// Fields as typed (numbers may be '' while editing).
const f = reactive({ sex: 'male' as Answers['sex'], birth_year: '' as number | '', height_cm: '' as number | '', body: 'unknown' as Answers['body'], body_fat_pct: '' as number | '' })

// The latest body fat logged with the measurements (#192), offered for the field, never copied
// by itself: "Utiliser" fills the field, saving stays the user's click.
const measuredFat = ref<Measurement | null>(null)
// Mean of the readings of the last 28 days (#193), the value recomputed goals use.
const fatTrend = ref<number | null>(null)
let fatReq = 0
function loadMeasuredFat() {
  // Only the latest request applies (mount and every save reload it).
  const req = ++fatReq
  api
    .measurements(addDays(now.value, -730), now.value)
    .then((l) => req === fatReq && (measuredFat.value = l.filter((m) => m.body_fat_pct !== null).at(-1) ?? null))
    .catch(() => req === fatReq && (measuredFat.value = null))
  api
    .expenditure()
    .then((e) => req === fatReq && (fatTrend.value = e.body_fat_trend))
    .catch(() => req === fatReq && (fatTrend.value = null))
}
const sameFat = computed(() => Math.round(Number(f.body_fat_pct) * 10) === Math.round((measuredFat.value?.body_fat_pct ?? NaN) * 10))
const measuredOn = computed(() => measuredFat.value && parse(measuredFat.value.day).toLocaleDateString('fr-FR', { day: 'numeric', month: 'long' }))
const useMeasuredFat = () => (f.body_fat_pct = measuredFat.value!.body_fat_pct!)

async function load() {
  loadMeasuredFat()
  try {
    const [p, g] = await Promise.all([api.profile(), api.goals()])
    answers.value = p.answers
    goals.value = g
    if (p.answers) Object.assign(f, { sex: p.answers.sex, birth_year: p.answers.birth_year, height_cm: p.answers.height_cm, body: p.answers.body, body_fat_pct: p.answers.body_fat_pct ?? '' })
    error.value = ''
  } catch (e) {
    error.value = e instanceof Error ? e.message : 'Échec du chargement.'
  } finally {
    loaded.value = true
  }
}
onMounted(load)
// Changed elsewhere (questionnaire redone, weigh-in, goals): the answers saved later start from
// the latest ones, so fields this card does not show are not overwritten; the fields being
// typed are left alone.
watch(revision, loadMeasuredFat)
watch(revision, () =>
  Promise.all([api.profile(), api.goals()])
    .then(([p, g]) => {
      answers.value = p.answers
      goals.value = g
    })
    .catch(() => {}),
)

const weight = computed(() => goals.value?.weight_kg ?? answers.value?.weight_kg ?? null)
const weighing = useSheet(false)

// After saving: the goals computed from the new answers, to apply or not.
const proposal = ref<{ answers: Answers; estimate: Estimate } | null>(null)
const busy = ref(false)

async function save() {
  if (!answers.value) return
  const fat = f.body_fat_pct === '' ? null : num(f.body_fat_pct)
  const [birth, height] = [f.birth_year, f.height_cm].map(num)
  if (!valid(birth) || !valid(height) || (fat !== null && !valid(fat))) {
    error.value = 'Vérifie l’année de naissance, la taille et la masse grasse.'
    return
  }
  busy.value = true
  error.value = ''
  proposal.value = null
  try {
    const next: Answers = { ...answers.value, sex: f.sex, birth_year: birth!, height_cm: height!, body: f.body, body_fat_pct: fat }
    const saved = await api.saveAnswers(next)
    answers.value = saved.answers
    const estimate = await api.estimate(saved.answers!)
    proposal.value = { answers: saved.answers!, estimate }
    toast.add({ title: 'Morphologie enregistrée', icon: 'i-iconoir-check-circle', color: 'success' })
  } catch (e) {
    error.value = e instanceof Error ? e.message : "Échec de l'enregistrement."
  } finally {
    busy.value = false
  }
}

const rows = computed(() => {
  const e = proposal.value?.estimate
  const g = goals.value
  if (!e || !g) return []
  return [
    { label: 'Calories', unit: 'kcal', now: g.kcal, next: e.kcal },
    { label: 'Protéines', unit: 'g', now: g.protein, next: e.protein },
    { label: 'Glucides', unit: 'g', now: g.carbs, next: e.carbs },
    { label: 'Lipides', unit: 'g', now: g.fat, next: e.fat },
  ]
})
const same = computed(() => rows.value.every((r) => Math.round(r.now) === Math.round(r.next)))

async function apply() {
  const p = proposal.value
  if (!p) return
  busy.value = true
  try {
    const { kcal, protein, carbs, fat } = p.estimate
    goals.value = await api.applyProfile({ answers: p.answers, kcal, protein, carbs, fat })
    proposal.value = null
    changed()
    toast.add({ title: 'Objectifs mis à jour', icon: 'i-iconoir-check-circle', color: 'success' })
  } catch (e) {
    error.value = e instanceof Error ? e.message : "Échec de l'enregistrement."
  } finally {
    busy.value = false
  }
}
// Automatic adjustments (#194), off by default: saved as soon as switched.
const switching = ref(false)
async function setAuto(on: boolean) {
  switching.value = true
  try {
    goals.value = await api.updateGoals({ auto_adjust: on })
    changed()
  } catch (e) {
    error.value = e instanceof Error ? e.message : "Échec de l'enregistrement."
  } finally {
    switching.value = false
  }
}
function weighed() {
  weighing.value = false
  changed()
}
</script>

<template>
  <UCard>
    <template #header><h2 class="font-bold text-highlighted">Morphologie</h2></template>
    <p v-if="!loaded" class="text-sm text-muted">Chargement…</p>
    <div v-else-if="!answers" class="flex flex-col items-start gap-3">
      <p class="text-sm text-muted">Le questionnaire n'a pas encore été rempli : il demande ta morphologie et ton activité pour te proposer des objectifs.</p>
      <UButton to="/objectifs/questionnaire" icon="i-iconoir-list">Remplir le questionnaire</UButton>
    </div>
    <form v-else class="flex flex-col gap-4" @submit.prevent="save">
      <div class="grid grid-cols-2 gap-3 sm:grid-cols-3">
        <UFormField label="Sexe" class="col-span-2 sm:col-span-1"><USelect v-model="f.sex" :items="sexItems" class="w-full" /></UFormField>
        <UFormField label="Année de naissance"><UInput v-model="f.birth_year" type="number" inputmode="numeric" class="w-full" /></UFormField>
        <UFormField label="Taille (cm)"><UInput v-model="f.height_cm" type="number" inputmode="numeric" class="w-full" /></UFormField>
      </div>
      <div class="grid grid-cols-2 gap-3">
        <UFormField label="Silhouette"><USelect v-model="f.body" :items="bodyItems" class="w-full" /></UFormField>
        <UFormField label="Masse grasse (%)" hint="facultatif"><UInput v-model="f.body_fat_pct" type="number" inputmode="decimal" step="0.1" class="w-full" /></UFormField>
      </div>
      <div v-if="measuredFat" class="-mt-2 flex flex-wrap items-center justify-end gap-2 text-sm text-muted" data-testid="measured-fat">
        <span class="num">Dernière mesure : {{ fmt1(measuredFat.body_fat_pct!) }} % le {{ measuredOn }}<template v-if="fatTrend !== null"> · tendance {{ fmt1(fatTrend) }} %</template></span>
        <UButton size="xs" variant="soft" :disabled="sameFat" @click="useMeasuredFat">Utiliser</UButton>
      </div>
      <div class="flex flex-wrap items-center justify-between gap-2 rounded-lg bg-elevated/50 px-3 py-2">
        <div>
          <p class="text-sm text-muted">Poids (tendance des pesées)</p>
          <p class="font-bold text-highlighted num">{{ weight !== null ? `${fmt1(weight)} kg` : '–' }}</p>
          <p v-if="weight !== null && answers && Math.round(answers.weight_kg * 10) !== Math.round(weight * 10)" class="text-xs text-muted num" data-testid="answers-weight">
            questionnaire : {{ fmt1(answers.weight_kg) }} kg (objectifs recalculés proposés dans l'historique)
          </p>
        </div>
        <UButton variant="ghost" icon="i-iconoir-scale-frame-enlarge" @click="weighing = true">Noter mon poids</UButton>
      </div>
      <USwitch
        :model-value="goals?.auto_adjust ?? false"
        :loading="switching"
        :disabled="!goals"
        label="Ajuster mes objectifs automatiquement"
        description="Quand ton poids ou ta masse grasse évoluent, tes objectifs sont recalculés et appliqués seuls, au plus une fois par semaine. Tu es prévenu et tu peux annuler."
        @update:model-value="setAuto"
      />
      <p class="text-sm text-muted">Tour de taille, hanches, bras… : tes mensurations se suivent dans l'<ULink to="/historique" class="text-primary">historique</ULink>.</p>
      <UAlert v-if="error" color="error" variant="soft" :title="error" icon="i-iconoir-warning-circle" />
      <UButton type="submit" variant="soft" class="self-start" :loading="busy">Enregistrer</UButton>
    </form>

    <div v-if="proposal" class="mt-4 flex flex-col gap-3 border-t border-default pt-4" data-testid="proposal">
      <p class="font-semibold text-highlighted">{{ same ? 'Tes objectifs restent adaptés.' : 'Objectifs recalculés avec ces données' }}</p>
      <div v-if="!same" class="goalcmp text-sm">
        <span />
        <span class="text-muted">Actuel</span>
        <span class="text-muted">Proposé</span>
        <template v-for="r in rows" :key="r.label">
          <span>{{ r.label }}</span>
          <span class="num text-muted">{{ fmt(r.now) }} {{ r.unit }}</span>
          <span class="num font-bold text-highlighted">{{ fmt(r.next) }} {{ r.unit }}</span>
        </template>
      </div>
      <div class="flex flex-wrap gap-2">
        <UButton v-if="!same" icon="i-iconoir-check" :loading="busy" @click="apply">Appliquer</UButton>
        <UButton variant="ghost" color="neutral" @click="proposal = null">{{ same ? 'Fermer' : 'Garder mes objectifs' }}</UButton>
      </div>
    </div>
  </UCard>
  <WeightSheet v-if="weighing" :day="now" :kg="weight" @close="weighing = false" @saved="weighed" />
</template>
