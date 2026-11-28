<script setup lang="ts">
import { reactive, ref } from 'vue'
import { api, type Ingredient } from '../api'
import { isBlank, num, valid } from '../numbers'

const props = defineProps<{ ingredient: Ingredient | null }>()
const emit = defineEmits<{ close: []; saved: [ingredient: Ingredient | null] }>()

const ing = props.ingredient
const f = reactive({
  name: ing?.name ?? '',
  kcal: (ing?.kcal ?? '') as number | '',
  protein: (ing?.protein ?? '') as number | '',
  carbs: (ing?.carbs ?? '') as number | '',
  fat: (ing?.fat ?? '') as number | '',
  piece_g: (ing?.piece_g ?? '') as number | '',
})
const error = ref('')
const busy = ref(false)
const confirmDelete = ref(false)

async function run(action: () => Promise<Ingredient | null>) {
  busy.value = true
  error.value = ''
  try {
    emit('saved', await action())
  } catch (e) {
    error.value = e instanceof Error ? e.message : 'Échec, réessaie.'
  } finally {
    busy.value = false
  }
}

function save() {
  const [kcal, protein, carbs, fat] = [f.kcal, f.protein, f.carbs, f.fat].map(num)
  const piece_g = isBlank(f.piece_g) ? null : num(f.piece_g)
  if (!f.name.trim()) return void (error.value = "Donne un nom à l'ingrédient.")
  if (![kcal, protein, carbs, fat].every(valid)) return void (error.value = 'Renseigne les valeurs pour 100 g (nombres positifs).')
  if (piece_g !== null && !(piece_g > 0)) return void (error.value = "Le poids d'une pièce doit être positif.")
  const body = { name: f.name, kcal, protein, carbs, fat, piece_g }
  run(() => (ing ? api.updateIngredient(ing.id, body) : api.createIngredient(body)))
}

function remove() {
  if (!ing) return
  if (!confirmDelete.value) {
    confirmDelete.value = true
    setTimeout(() => (confirmDelete.value = false), 3000)
    return
  }
  run(async () => {
    await api.deleteIngredient(ing.id)
    return null
  })
}
</script>

<template>
  <div class="scrim" @click.self="emit('close')">
    <form class="sheet" novalidate @submit.prevent="save">
      <div class="sheet-head">
        <h2>{{ ing ? "Modifier l'ingrédient" : 'Nouvel ingrédient' }}</h2>
        <button type="button" class="iconbtn" aria-label="Fermer" @click="emit('close')">×</button>
      </div>
      <div class="field"><label for="iName">Nom</label><input id="iName" v-model="f.name" maxlength="80" placeholder="ex. Riz basmati cru" /></div>
      <p class="hint">Valeurs pour 100 g (voir l'étiquette).</p>
      <div class="grid4">
        <div class="field"><label for="iKcal">kcal</label><input id="iKcal" v-model="f.kcal" type="number" inputmode="decimal" min="0" /></div>
        <div class="field"><label for="iP">Protéines g</label><input id="iP" v-model="f.protein" type="number" inputmode="decimal" min="0" step="0.1" /></div>
        <div class="field"><label for="iG">Glucides g</label><input id="iG" v-model="f.carbs" type="number" inputmode="decimal" min="0" step="0.1" /></div>
        <div class="field"><label for="iL">Lipides g</label><input id="iL" v-model="f.fat" type="number" inputmode="decimal" min="0" step="0.1" /></div>
      </div>
      <div class="field"><label for="iPiece">Poids d'une pièce (g), facultatif</label><input id="iPiece" v-model="f.piece_g" type="number" inputmode="decimal" min="0" placeholder="ex. 60 pour un œuf" /></div>
      <p v-if="error" class="hint err">{{ error }}</p>
      <div class="actions">
        <button v-if="ing" type="button" class="btn danger" :disabled="busy" @click="remove">{{ confirmDelete ? 'Confirmer' : 'Supprimer' }}</button>
        <button type="submit" class="btn primary" :disabled="busy">Enregistrer</button>
      </div>
    </form>
  </div>
</template>
