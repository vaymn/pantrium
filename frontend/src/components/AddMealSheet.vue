<script setup lang="ts">
import { computed, reactive, ref } from 'vue'
import { api, type Dish, type Slot } from '../api'
import { SLOTS, fmtPortions, r0, r1, slotNow } from '../format'
import { num, valid } from '../numbers'

const props = defineProps<{ day: string; dishes: Dish[] }>()
const emit = defineEmits<{ close: []; saved: [] }>()

const slot = ref<Slot>(slotNow())
// Once the user picks a slot, choosing a dish no longer overrides it.
const slotTouched = ref(false)
const dish = ref<Dish | null>(null)
const qty = ref(1)
const f = reactive({ name: '', description: '', note: '', kcal: '' as number | '', protein: '' as number | '', carbs: '' as number | '', fat: '' as number | '' })
const error = ref('')
const busy = ref(false)

// Dishes usually eaten at this moment of the day first; the API already sorts by recent use.
const available = computed(() => {
  const fit = (d: Dish) => (d.default_slot === slot.value ? 1 : 0)
  return props.dishes.filter((d) => d.available).sort((a, b) => fit(b) - fit(a))
})
const maxQty = computed(() => (dish.value?.kind === 'batch' ? dish.value.portions_left ?? 0 : Infinity))

function pick(d: Dish) {
  dish.value = d
  // A batch may have only half a portion left.
  qty.value = d.kind === 'batch' ? Math.min(1, d.portions_left ?? 0) : 1
  if (d.default_slot && !slotTouched.value) slot.value = d.default_slot
}

async function save() {
  error.value = ''
  const d = dish.value
  const [kcal, protein, carbs, fat] = [f.kcal, f.protein, f.carbs, f.fat].map(num)
  if (d) {
    if (!(qty.value > 0) || qty.value > maxQty.value) return void (error.value = 'Il ne reste pas assez de portions de ce plat.')
  } else {
    if (!f.name.trim()) return void (error.value = 'Donne un nom au repas.')
    if (![kcal, protein, carbs, fat].every(valid)) return void (error.value = 'Renseigne kcal, protéines, glucides et lipides (nombres positifs).')
  }
  busy.value = true
  try {
    if (d) await api.eatDish(d.id, { day: props.day, slot: slot.value, portions: qty.value })
    else await api.createMeal({ day: props.day, slot: slot.value, name: f.name, description: f.description, kcal, protein, carbs, fat, note: f.note || null })
    emit('saved')
  } catch (e) {
    error.value = e instanceof Error ? e.message : 'Échec, réessaie.'
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <div class="scrim" @click.self="emit('close')">
    <form class="sheet" novalidate @submit.prevent="save">
      <div class="sheet-head">
        <h2>Ajouter un repas</h2>
        <button type="button" class="iconbtn" aria-label="Fermer" @click="emit('close')">×</button>
      </div>
      <div class="field">
        <label for="mSlot">Moment</label>
        <select id="mSlot" v-model="slot" @change="slotTouched = true"><option v-for="[k, l] in SLOTS" :key="k" :value="k">{{ l }}</option></select>
      </div>

      <template v-if="!dish">
        <div v-if="available.length" class="field">
          <label>Une portion d'un de tes plats ?</label>
          <div class="chips">
            <button v-for="d in available" :key="d.id" type="button" class="chip" :class="{ low: d.kind === 'batch' && (d.portions_left ?? 0) <= 1 }" @click="pick(d)">
              <b>{{ d.name }}</b>
              <span class="num">{{ r0(d.kcal) }} kcal · {{ d.kind === 'batch' ? `${fmtPortions(d.portions_left ?? 0)} portion(s)` : 'récurrent' }}</span>
            </button>
          </div>
        </div>
        <div class="grid2">
          <div class="field"><label for="mName">Nom</label><input id="mName" v-model="f.name" maxlength="80" /></div>
          <div class="field"><label for="mDesc">Description</label><input id="mDesc" v-model="f.description" /></div>
        </div>
        <div class="grid4">
          <div class="field"><label for="mKcal">kcal</label><input id="mKcal" v-model="f.kcal" type="number" inputmode="numeric" min="0" /></div>
          <div class="field"><label for="mP">Protéines g</label><input id="mP" v-model="f.protein" type="number" inputmode="decimal" min="0" step="0.1" /></div>
          <div class="field"><label for="mG">Glucides g</label><input id="mG" v-model="f.carbs" type="number" inputmode="decimal" min="0" step="0.1" /></div>
          <div class="field"><label for="mL">Lipides g</label><input id="mL" v-model="f.fat" type="number" inputmode="decimal" min="0" step="0.1" /></div>
        </div>
        <div class="field"><label for="mNote">Note</label><input id="mNote" v-model="f.note" placeholder="ex. portion estimée à 350 g" /></div>
      </template>

      <div v-else class="dishsel">
        <div class="who">{{ dish.name }}<small class="num">{{ r0(dish.kcal * qty) }} kcal · P {{ r1(dish.protein * qty) }} · G {{ r1(dish.carbs * qty) }} · L {{ r1(dish.fat * qty) }}</small></div>
        <div class="stepper">
          <button type="button" aria-label="Une demi-portion de moins" :disabled="qty <= 0.5" @click="qty -= 0.5">−</button>
          <output class="num">{{ fmtPortions(qty) }}</output>
          <button type="button" aria-label="Une demi-portion de plus" :disabled="qty + 0.5 > maxQty" @click="qty += 0.5">+</button>
        </div>
        <button type="button" class="linkbtn" @click="dish = null">Autre chose</button>
      </div>

      <p v-if="error" class="hint err">{{ error }}</p>
      <div class="actions"><button type="submit" class="btn primary" :disabled="busy">Enregistrer</button></div>
    </form>
  </div>
</template>
