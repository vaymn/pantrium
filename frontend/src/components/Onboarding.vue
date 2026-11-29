<script setup lang="ts">
// Onboarding questionnaire (#119): one question per screen, then the proposed goals with the
// whole computation, compared to the current goals, adjustable before saving. Nothing changes
// until "Enregistrer". The method lives in pantrium_core::profile (see issue #119).
import { computed, onMounted, reactive, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { useToast } from '@nuxt/ui/composables/useToast'
import { api, type Answers, type Estimate, type Goals, type SportKind } from '../api'
import { fmt, fmt1, today } from '../format'
import { num, valid } from '../numbers'

const emit = defineEmits<{ saved: [] }>()
const router = useRouter()
const toast = useToast()

const year = Number(today().slice(0, 4))
// Fields as typed (numbers may be '' while editing).
const a = reactive({
  sex: 'male' as Answers['sex'],
  birth_year: '' as number | '',
  height_cm: '' as number | '',
  weight_kg: '' as number | '',
  body: 'unknown' as Answers['body'],
  body_fat_pct: '' as number | '',
  work: 'seated' as Answers['work'],
  walking: 'medium' as Answers['walking'],
  logs_sport: true,
  sports: [] as { kind: SportKind; sessions_per_week: number | ''; minutes: number | '' }[],
  aim: 'maintain' as Answers['aim'],
  pace_kg_week: 0.5,
  adjust_pct: 0,
  conditions: [] as Answers['conditions'],
})
const current = ref<Goals | null>(null)
const known = ref(false) // answers existed: a new pass
const loading = ref(true)
const error = ref('')

onMounted(async () => {
  try {
    const [p, g] = await Promise.all([api.profile(), api.goals()])
    current.value = g
    if (p.answers) {
      known.value = true
      Object.assign(a, { ...p.answers, body_fat_pct: p.answers.body_fat_pct ?? '', sports: p.answers.sports.map((s) => ({ ...s })) })
    }
    // The weight of the goals is the latest one.
    if (g.weight_kg) a.weight_kg = g.weight_kg
  } catch (e) {
    error.value = e instanceof Error ? e.message : 'Échec du chargement.'
  } finally {
    loading.value = false
  }
})

const sexItems = [
  { value: 'male', label: 'Homme' },
  { value: 'female', label: 'Femme' },
  { value: 'unspecified', label: 'Je préfère ne pas dire', description: 'Moyenne des deux formules' },
]
const bodyItems = [
  { value: 'very_lean', label: 'Très sec', description: 'Muscles bien visibles' },
  { value: 'lean', label: 'Sec', description: 'Plutôt athlétique' },
  { value: 'average', label: 'Moyen' },
  { value: 'overweight', label: 'Un peu enveloppé' },
  { value: 'obese', label: 'Nettement enveloppé' },
  { value: 'unknown', label: 'Je ne sais pas', description: 'Estimé depuis la taille, le poids et l\'âge' },
]
const workItems = [
  { value: 'seated', label: 'Assis', description: 'Bureau, télétravail, conduite' },
  { value: 'seated_moving', label: 'Assis, avec des déplacements', description: 'Enseignant, trajets à pied ou à vélo' },
  { value: 'standing', label: 'Debout, en marchant', description: 'Vente, soins, service, cuisine' },
  { value: 'manual', label: 'Manuel', description: 'Artisan, magasinier, jardinier' },
  { value: 'heavy_manual', label: 'Manuel lourd', description: 'Bâtiment, agriculture, déménagement' },
]
const walkingItems = [
  { value: 'low', label: 'Peu' },
  { value: 'medium', label: 'Un peu chaque jour' },
  { value: 'high', label: 'Beaucoup', description: 'Plus d\'une heure par jour' },
]
const sportItems = [
  { value: true, label: 'Je note mes séances', description: 'Chaque séance notée ajoute la moitié de sa dépense à l\'objectif du jour (recommandé)' },
  { value: false, label: 'Je ne note pas mes séances', description: 'Ton sport habituel est inclus dans l\'objectif de tous les jours' },
]
const kindItems = [
  { value: 'walking', label: 'Marche rapide' },
  { value: 'cycling', label: 'Vélo' },
  { value: 'running', label: 'Course' },
  { value: 'swimming', label: 'Natation' },
  { value: 'strength', label: 'Musculation' },
  { value: 'team_sport', label: 'Sport collectif' },
  { value: 'other', label: 'Autre' },
]
const aimItems = [
  { value: 'lose', label: 'Perdre du poids' },
  { value: 'maintain', label: 'Garder mon poids' },
  { value: 'gain', label: 'Prendre du poids', description: 'Prise de muscle' },
]
const paceItems = computed(() =>
  (a.aim === 'gain' ? [0.1, 0.25, 0.4] : [0.25, 0.5, 0.75, 1]).map((v) => ({ value: v, label: `${fmt1(v)} kg / semaine` })),
)
// A pace that does not fit the new aim goes back to its default; a saved one is kept.
watch(() => a.aim, (aim) => {
  if (!paceItems.value.some((p) => p.value === a.pace_kg_week)) a.pace_kg_week = aim === 'gain' ? 0.25 : 0.5
})
const conditionItems = [
  { value: 'pregnant', label: 'Enceinte ou allaitante' },
  { value: 'diabetes', label: 'Diabète traité' },
  { value: 'kidney', label: 'Maladie rénale' },
  { value: 'eating_disorder', label: 'Antécédent de trouble alimentaire' },
]

const steps = ['Toi', 'Silhouette', 'Activité', 'Sport', 'But', 'Santé', 'Résultat']
const step = ref(0)
const result = computed(() => step.value === steps.length - 1)

function answers(): Answers | string {
  const [birth, height, weight] = [a.birth_year, a.height_cm, a.weight_kg].map(num)
  if (!Number.isInteger(birth) || birth! < 1900 || birth! > year) return "Indique ton année de naissance."
  if (year - birth! < 18) return 'Le questionnaire est réservé aux adultes.'
  if (!valid(height) || height! < 120 || height! > 230) return 'Indique ta taille en cm (120 à 230).'
  if (!valid(weight) || weight! < 30 || weight! > 300) return 'Indique ton poids en kg.'
  const fat = a.body_fat_pct === '' ? null : num(a.body_fat_pct)
  if (fat !== null && (!valid(fat) || fat! < 3 || fat! > 70)) return 'Masse grasse : entre 3 et 70 %.'
  const sports = a.logs_sport
    ? []
    : a.sports.map((s) => ({ kind: s.kind, sessions_per_week: num(s.sessions_per_week) ?? 0, minutes: num(s.minutes) ?? 0 }))
  return {
    sex: a.sex,
    birth_year: birth!,
    height_cm: height!,
    weight_kg: weight!,
    body: a.body,
    body_fat_pct: fat,
    work: a.work,
    walking: a.walking,
    logs_sport: a.logs_sport,
    sports,
    aim: a.aim,
    pace_kg_week: a.aim === 'maintain' ? 0 : a.pace_kg_week,
    adjust_pct: a.adjust_pct,
    conditions: a.conditions,
  }
}

// Which step holds a field, to go back to it when an answer is missing.
function stepOf(msg: string) {
  return /taille|poids|naissance|adultes/.test(msg) ? 0 : /grasse/.test(msg) ? 1 : step.value
}

const estimate = ref<Estimate | null>(null)
let latest = 0
// The goals to save: the proposal, editable.
const f = reactive({ kcal: '' as number | '', protein: '' as number | '', carbs: '' as number | '', fat: '' as number | '' })
const busy = ref(false)
async function compute() {
  const ans = answers()
  if (typeof ans === 'string') {
    error.value = ans
    step.value = stepOf(ans)
    return false
  }
  busy.value = true
  const req = ++latest
  try {
    const e = await api.estimate(ans)
    // A newer computation (adjustment clicked again) wins.
    if (req !== latest) return false
    estimate.value = e
    Object.assign(f, { kcal: e.kcal, protein: e.protein, carbs: e.carbs, fat: e.fat })
    error.value = ''
    return true
  } catch (e) {
    error.value = e instanceof Error ? e.message : 'Échec du calcul.'
    return false
  } finally {
    busy.value = false
  }
}

async function next() {
  error.value = ''
  if (step.value === 0) {
    const ans = answers()
    if (typeof ans === 'string' && stepOf(ans) === 0) return void (error.value = ans)
  }
  if (step.value === 3 && !a.logs_sport) {
    if (!a.sports.length) return void (error.value = 'Ajoute ton sport habituel, ou choisis « Je note mes séances ».')
    if (a.sports.some((s) => !(num(s.sessions_per_week) > 0) || !(num(s.minutes) > 0)))
      return void (error.value = 'Indique le nombre de séances et leur durée.')
  }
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

// Fat is 30 % of kcal unless moved to keep 130 g of carbs or 0.8 g per kg.
const fatNote = computed(() => {
  const e = estimate.value
  if (!e) return ''
  const share = Math.round((e.fat * 9 * 100) / e.kcal)
  return Math.abs(share - 30) <= 1
    ? '30 % des kcal en lipides, le reste en glucides'
    : `${share} % des kcal en lipides (ajusté pour garder assez de glucides ou de lipides), le reste en glucides`
})
const workLabel = computed(() => workItems.find((w) => w.value === a.work)?.label ?? '')
const rows = computed(() => {
  const c = current.value
  return [
    { key: 'kcal', label: 'Calories', unit: 'kcal', now: c?.kcal },
    { key: 'protein', label: 'Protéines', unit: 'g', now: c?.protein },
    { key: 'carbs', label: 'Glucides', unit: 'g', now: c?.carbs },
    { key: 'fat', label: 'Lipides', unit: 'g', now: c?.fat },
  ] as const
})

async function save() {
  const ans = answers()
  const vals = [f.kcal, f.protein, f.carbs, f.fat].map(num)
  if (typeof ans === 'string') return void (error.value = ans)
  if (!vals.every(valid)) return void (error.value = 'Renseigne les quatre objectifs.')
  busy.value = true
  try {
    const [kcal, protein, carbs, fat] = vals as number[]
    await api.applyProfile({ answers: ans, kcal, protein, carbs, fat })
    toast.add({ title: 'Objectifs enregistrés', icon: 'i-iconoir-check-circle', color: 'success' })
    emit('saved')
    router.push('/jour')
  } catch (e) {
    error.value = e instanceof Error ? e.message : "Échec de l'enregistrement."
  } finally {
    busy.value = false
  }
}
async function later() {
  try {
    await api.dismissProfile()
  } catch {
    // Not offered again on this device anyway: the banner is gone until reload.
  }
  emit('saved')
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
        <div v-else-if="estimate" class="flex flex-col gap-4">
          <div>
            <p class="text-sm text-muted">Objectif proposé</p>
            <p class="text-3xl font-extrabold text-highlighted num">{{ fmt(estimate.kcal) }} kcal</p>
            <p v-if="!estimate.sport_in_goal" class="text-sm text-muted">+ la moitié de chaque séance de sport notée (400 kcal au plus)</p>
          </div>
          <ol class="calc text-sm num">
            <li>
              <span>Repos</span><b>{{ fmt(estimate.bmr) }} kcal</b>
              <small v-if="estimate.bmr_cunningham !== null">moyenne de deux formules ({{ fmt(estimate.bmr_mifflin) }} et {{ fmt(estimate.bmr_cunningham) }}), {{ fmt1(estimate.body_fat_pct) }} % de masse grasse</small>
              <small v-else>formule Mifflin-St Jeor</small>
            </li>
            <li><span>× activité {{ workLabel.toLowerCase() }}</span><b>× {{ estimate.pal.toLocaleString('fr-FR') }}</b><small>sans le sport</small></li>
            <li v-if="estimate.sport_in_goal"><span>+ sport habituel</span><b>+ {{ fmt(estimate.sport_kcal) }} kcal</b><small>la moitié de sa dépense, chaque jour</small></li>
            <li>
              <span>Ajustement personnel</span>
              <span class="flex items-center gap-1">
                <UButton size="xs" color="neutral" variant="soft" icon="i-iconoir-minus" :disabled="a.adjust_pct <= -20 || busy" aria-label="Je dépense moins" @click="adjust(-5)" />
                <b class="min-w-12 text-center">{{ a.adjust_pct > 0 ? '+' : '' }}{{ a.adjust_pct }} %</b>
                <UButton size="xs" color="neutral" variant="soft" icon="i-iconoir-plus" :disabled="a.adjust_pct >= 20 || busy" aria-label="Je dépense plus" @click="adjust(5)" />
              </span>
              <small>si tu sais que tu dépenses moins (ou plus) que l'estimation</small>
            </li>
            <li><span>= dépense estimée</span><b>{{ fmt(estimate.maintenance) }} kcal</b></li>
            <li v-if="estimate.aim !== 'maintain'">
              <span>{{ estimate.aim === 'lose' ? 'Déficit' : 'Surplus' }}</span><b>{{ estimate.kcal > estimate.maintenance ? '+' : '' }}{{ fmt(estimate.kcal - estimate.maintenance) }} kcal</b>
              <small>≈ {{ fmt1(Math.abs(estimate.pace_kg_week)) }} kg / semaine</small>
            </li>
            <li><span>Protéines</span><b>{{ fmt(estimate.protein) }} g</b><small>sur un poids de référence de {{ fmt1(estimate.reference_weight_kg) }} kg</small></li>
            <li><span>Lipides, glucides</span><b>{{ fmt(estimate.fat) }} g, {{ fmt(estimate.carbs) }} g</b><small>{{ fatNote }}</small></li>
          </ol>
          <UAlert v-for="w in estimate.warnings" :key="w" color="warning" variant="soft" icon="i-iconoir-warning-triangle" :title="w" />

          <div>
            <p class="mb-2 font-semibold text-highlighted">Tes objectifs</p>
            <div class="goalcmp text-sm">
              <span />
              <span class="text-muted">Actuel</span>
              <span class="text-muted">Nouveau</span>
              <template v-for="r in rows" :key="r.key">
                <span>{{ r.label }}</span>
                <span class="num text-muted">{{ r.now !== undefined ? `${fmt(r.now)} ${r.unit}` : '–' }}</span>
                <UInput v-model="f[r.key]" type="number" inputmode="numeric" :aria-label="`${r.label}, nouvel objectif`" size="sm" class="w-full"><template #trailing><span class="text-xs text-muted">{{ r.unit }}</span></template></UInput>
              </template>
            </div>
          </div>
          <p class="text-xs text-muted">Estimation indicative (±10 % environ), pas un avis médical.</p>
        </div>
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
