<script setup lang="ts">
import { computed, reactive, ref } from 'vue'
import { api, type Dish, type DishKind, type Slot } from '../api'
import { SLOTS, r0, r1 } from '../format'

const props = defineProps<{ dish: Dish | null }>()
const emit = defineEmits<{ close: []; saved: [] }>()

const editing = props.dish
const f = reactive({
  kind: (editing?.kind ?? 'batch') as DishKind,
  name: editing?.name ?? '',
  description: editing?.description ?? '',
  default_slot: (editing?.default_slot ?? '') as Slot | '',
  portions: editing?.portions ?? 4,
  portions_left: editing?.portions_left ?? 0,
  macros_for: 'total' as 'total' | 'portion',
  kcal: editing ? r1(editing.kcal) : ('' as number | ''),
  protein: editing ? r1(editing.protein) : ('' as number | ''),
  carbs: editing ? r1(editing.carbs) : ('' as number | ''),
  fat: editing ? r1(editing.fat) : ('' as number | ''),
})
const error = ref('')
const busy = ref(false)
const confirmDelete = ref(false)

const batch = computed(() => f.kind === 'batch')
// New batch dishes are entered for the whole pot by default; edits are always per portion.
const perTotal = computed(() => !editing && batch.value && f.macros_for === 'total')

const isBlank = (v: unknown) => v === null || v === undefined || String(v).trim() === ''
const num = (v: unknown) => (isBlank(v) ? NaN : Number(v))
const valid = (v: number) => Number.isFinite(v) && v >= 0

const perPortion = computed(() => {
  const div = perTotal.value ? num(f.portions) : 1
  const k = num(f.kcal) / div
  return perTotal.value && valid(k) && div > 0
    ? `Par portion : ${r0(k)} kcal · P ${r1(num(f.protein) / div)} g · G ${r1(num(f.carbs) / div)} g · L ${r1(num(f.fat) / div)} g`
    : ''
})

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

function save() {
  const [kcal, protein, carbs, fat] = [f.kcal, f.protein, f.carbs, f.fat].map(num)
  if (![kcal, protein, carbs, fat].every(valid)) {
    error.value = 'Renseigne kcal, protéines, glucides et lipides (nombres positifs).'
    return
  }
  const portions = num(f.portions)
  if (batch.value && !(portions > 0)) {
    error.value = 'Indique le nombre de portions.'
    return
  }
  const default_slot = f.default_slot || null
  if (editing) {
    // Only send the stock fields the user changed: the agent may have eaten portions
    // since this sheet was opened, and the server keeps the current stock otherwise.
    const stock: { portions?: number; portions_left?: number } = {}
    if (batch.value) {
      if (portions !== editing.portions) stock.portions = portions
      if (num(f.portions_left) !== editing.portions_left) {
        const left = num(f.portions_left)
        if (!valid(left) || left > portions) {
          error.value = 'Les portions restantes doivent être entre 0 et le nombre de portions.'
          return
        }
        stock.portions_left = left
      }
    }
    // Macros are shown rounded; resend only edited ones so unrounded per-portion values survive.
    const macros: { kcal?: number; protein?: number; carbs?: number; fat?: number } = {}
    if (kcal !== r1(editing.kcal)) macros.kcal = kcal
    if (protein !== r1(editing.protein)) macros.protein = protein
    if (carbs !== r1(editing.carbs)) macros.carbs = carbs
    if (fat !== r1(editing.fat)) macros.fat = fat
    run(() => api.updateDish(editing.id, { name: f.name, description: f.description, default_slot, ...macros, ...stock }))
  } else {
    run(() =>
      api.createDish({
        kind: f.kind, name: f.name, description: f.description, default_slot, kcal, protein, carbs, fat,
        ...(batch.value ? { portions, macros_for: f.macros_for } : {}),
      }),
    )
  }
}

function remove() {
  if (!editing) return
  if (!confirmDelete.value) {
    confirmDelete.value = true
    setTimeout(() => (confirmDelete.value = false), 3000)
    return
  }
  run(() => api.deleteDish(editing.id))
}
</script>

<template>
  <div class="scrim" @click.self="emit('close')">
    <form class="sheet" novalidate @submit.prevent="save">
      <div class="sheet-head">
        <h2>{{ editing ? 'Modifier le plat' : 'Nouveau plat' }}</h2>
        <button type="button" class="iconbtn" aria-label="Fermer" @click="emit('close')">×</button>
      </div>
      <div v-if="!editing" class="field">
        <label for="dKind">Type de plat</label>
        <select id="dKind" v-model="f.kind">
          <option value="batch">Meal prep : des portions à décompter</option>
          <option value="recurring">Récurrent : je le refais souvent, pas de compteur</option>
        </select>
      </div>
      <div class="grid2">
        <div class="field"><label for="dName">Nom du plat</label><input id="dName" v-model="f.name" maxlength="80" :placeholder="batch ? 'ex. Chili con carne' : 'ex. Porridge du matin'" /></div>
        <div class="field">
          <label for="dSlot">Moment habituel</label>
          <select id="dSlot" v-model="f.default_slot">
            <option value="">Aucun</option>
            <option v-for="[k, l] in SLOTS" :key="k" :value="k">{{ l }}</option>
          </select>
        </div>
      </div>
      <div v-if="batch" class="grid2">
        <div class="field"><label for="dPortions">Nombre de portions</label><input id="dPortions" v-model="f.portions" type="number" inputmode="decimal" min="0.5" step="0.5" /></div>
        <div v-if="editing" class="field"><label for="dLeft">Portions restantes</label><input id="dLeft" v-model="f.portions_left" type="number" inputmode="decimal" min="0" step="0.5" /></div>
        <div v-else class="field">
          <label for="dFor">Les valeurs sont pour</label>
          <select id="dFor" v-model="f.macros_for"><option value="total">Tout le plat</option><option value="portion">Une portion</option></select>
        </div>
      </div>
      <div class="field">
        <label for="dDesc">{{ batch ? 'Ingrédients (pour tout le plat)' : 'Ce que contient une portion' }}</label>
        <textarea id="dDesc" v-model="f.description" />
      </div>
      <p class="hint">{{ perTotal ? 'Valeurs pour tout le plat :' : 'Valeurs pour une portion :' }}</p>
      <div class="grid4">
        <div class="field"><label for="dKcal">kcal</label><input id="dKcal" v-model="f.kcal" type="number" inputmode="numeric" min="0" /></div>
        <div class="field"><label for="dP">Protéines g</label><input id="dP" v-model="f.protein" type="number" inputmode="decimal" min="0" step="0.1" /></div>
        <div class="field"><label for="dG">Glucides g</label><input id="dG" v-model="f.carbs" type="number" inputmode="decimal" min="0" step="0.1" /></div>
        <div class="field"><label for="dL">Lipides g</label><input id="dL" v-model="f.fat" type="number" inputmode="decimal" min="0" step="0.1" /></div>
      </div>
      <p v-if="perPortion" class="hint num">{{ perPortion }}</p>
      <p v-if="error" class="hint err">{{ error }}</p>
      <div class="actions">
        <button v-if="editing" type="button" class="btn danger" :disabled="busy" @click="remove">{{ confirmDelete ? 'Confirmer' : 'Supprimer' }}</button>
        <button type="submit" class="btn primary" :disabled="busy">Enregistrer le plat</button>
      </div>
    </form>
  </div>
</template>
