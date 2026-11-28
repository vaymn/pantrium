<script setup lang="ts">
import { computed, reactive, ref, watch } from 'vue'
import { api, type Ingredient, type Recipe, type Slot } from '../api'
import { SLOTS, r0, r1 } from '../format'
import { num } from '../numbers'

// `created`: an ingredient just created from this editor; it is added to the recipe.
const props = defineProps<{ recipe: Recipe | null; ingredients: Ingredient[]; created: Ingredient | null }>()
const emit = defineEmits<{ close: []; saved: []; newIngredient: [] }>()

const rec = props.recipe
const f = reactive({
  name: rec?.name ?? '',
  description: rec?.description ?? '',
  portions: (rec?.portions ?? 4) as number | '',
  default_slot: (rec?.default_slot ?? '') as Slot | '',
})
const items = ref((rec?.items ?? []).map((i) => ({ ingredient_id: i.ingredient_id, grams: i.grams as number | '' })))
const error = ref('')
const busy = ref(false)
const confirmDelete = ref(false)

const byId = computed(() => new Map(props.ingredients.map((i) => [i.id, i])))

// Live totals from the ingredients' macros per 100 g (the server computes the same).
const total = computed(() =>
  items.value.reduce(
    (t, it) => {
      const ing = byId.value.get(it.ingredient_id)
      const g = num(it.grams)
      if (!ing || !(g > 0)) return t
      const k = g / 100
      return { kcal: t.kcal + ing.kcal * k, protein: t.protein + ing.protein * k, carbs: t.carbs + ing.carbs * k, fat: t.fat + ing.fat * k }
    },
    { kcal: 0, protein: 0, carbs: 0, fat: 0 },
  ),
)
const portions = computed(() => num(f.portions))
const pieces = (it: { ingredient_id: string; grams: number | '' }) => {
  const p = byId.value.get(it.ingredient_id)?.piece_g
  const g = num(it.grams)
  return p && g > 0 ? `≈ ${r1(g / p).toLocaleString('fr-FR')} pièce(s)` : ''
}

const addItem = () => items.value.push({ ingredient_id: props.ingredients[0]?.id ?? '', grams: '' })

watch(
  () => props.created,
  (ing) => {
    if (!ing) return
    // Fill the last line if it has no quantity yet, otherwise add a line.
    const last = items.value[items.value.length - 1]
    if (last && String(last.grams).trim() === '') last.ingredient_id = ing.id
    else items.value.push({ ingredient_id: ing.id, grams: '' })
  },
)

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
  if (!f.name.trim()) return void (error.value = 'Donne un nom à la recette.')
  const p = portions.value
  if (!(p > 0) || (p * 2) % 1 !== 0) return void (error.value = 'Le nombre de portions doit être positif, par demi-portion.')
  const list = items.value.map((it) => ({ ingredient_id: it.ingredient_id, grams: num(it.grams) }))
  if (list.some((it) => !it.ingredient_id || !(it.grams > 0))) return void (error.value = 'Chaque ligne doit avoir un ingrédient et une quantité positive.')
  const body = { name: f.name, description: f.description, portions: p, default_slot: f.default_slot || null, items: list }
  run(() => (rec ? api.updateRecipe(rec.id, body) : api.createRecipe(body)))
}

function remove() {
  if (!rec) return
  if (!confirmDelete.value) {
    confirmDelete.value = true
    setTimeout(() => (confirmDelete.value = false), 3000)
    return
  }
  run(() => api.deleteRecipe(rec.id))
}
</script>

<template>
  <div class="scrim" @click.self="emit('close')">
    <form class="sheet" novalidate @submit.prevent="save">
      <div class="sheet-head">
        <h2>{{ rec ? 'Modifier la recette' : 'Nouvelle recette' }}</h2>
        <button type="button" class="iconbtn" aria-label="Fermer" @click="emit('close')">×</button>
      </div>
      <div class="field"><label for="rName">Nom</label><input id="rName" v-model="f.name" maxlength="80" placeholder="ex. Chili con carne" /></div>
      <div class="grid2">
        <div class="field"><label for="rPortions">Portions</label><input id="rPortions" v-model="f.portions" type="number" inputmode="decimal" min="0.5" step="0.5" /></div>
        <div class="field">
          <label for="rSlot">Moment habituel</label>
          <select id="rSlot" v-model="f.default_slot">
            <option value="">Aucun</option>
            <option v-for="[k, l] in SLOTS" :key="k" :value="k">{{ l }}</option>
          </select>
        </div>
      </div>

      <div class="field">
        <label>Ingrédients</label>
        <p v-if="!ingredients.length" class="hint">Crée d'abord tes ingrédients (macros pour 100 g).</p>
        <div v-for="(it, n) in items" :key="n" class="itemrow">
          <select v-model="it.ingredient_id" :aria-label="`Ingrédient ${n + 1}`">
            <option v-for="i in ingredients" :key="i.id" :value="i.id">{{ i.name }}</option>
          </select>
          <input v-model="it.grams" type="number" inputmode="decimal" min="0" :aria-label="`Quantité en grammes de l'ingrédient ${n + 1}`" placeholder="g" />
          <button type="button" class="iconbtn" :aria-label="`Retirer l'ingrédient ${n + 1}`" @click="items.splice(n, 1)">×</button>
          <span v-if="pieces(it)" class="hint num">{{ pieces(it) }}</span>
        </div>
        <div class="actions">
          <button type="button" class="btn" :disabled="!ingredients.length" @click="addItem">+ Ingrédient</button>
          <button type="button" class="linkbtn" @click="emit('newIngredient')">Nouvel ingrédient…</button>
        </div>
      </div>

      <p class="hint num">
        Total : {{ r0(total.kcal) }} kcal · P {{ r1(total.protein) }} · G {{ r1(total.carbs) }} · L {{ r1(total.fat) }} g
        <template v-if="portions > 0"><br />Par portion : {{ r0(total.kcal / portions) }} kcal · P {{ r1(total.protein / portions) }} · G {{ r1(total.carbs / portions) }} · L {{ r1(total.fat / portions) }} g</template>
      </p>
      <div class="field"><label for="rDesc">Étapes, remarques</label><textarea id="rDesc" v-model="f.description" /></div>
      <p v-if="error" class="hint err">{{ error }}</p>
      <div class="actions">
        <button v-if="rec" type="button" class="btn danger" :disabled="busy" @click="remove">{{ confirmDelete ? 'Confirmer' : 'Supprimer' }}</button>
        <button type="submit" class="btn primary" :disabled="busy">Enregistrer</button>
      </div>
    </form>
  </div>
</template>
