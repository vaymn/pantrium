<script setup lang="ts">
import Sheet from './Sheet.vue'
import { computed, reactive, ref } from 'vue'
import { api, type Dish, type Slot } from '../api'
import { fmt, fmt1, fmtPortions, slotNow, SLOTS } from '../format'
import { num, valid } from '../numbers'

// `dish`: preselected when opened from a dish's Manger button.
const props = defineProps<{ day: string; dishes: Dish[]; dish?: Dish | null }>()
const emit = defineEmits<{ close: []; saved: [] }>()

const slot = ref<Slot>(slotNow())
const slotItems = SLOTS.map(([value, label]) => ({ value, label }))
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
// The list may reload while the form is open (the agent eats too): use the latest stock.
const current = computed(() => props.dishes.find((x) => x.id === dish.value?.id) ?? dish.value)
const maxQty = computed(() => (current.value?.kind === 'batch' ? current.value.portions_left ?? 0 : Infinity))

function pick(d: Dish) {
  dish.value = d
  // A batch may have only half a portion left.
  qty.value = d.kind === 'batch' ? Math.min(1, d.portions_left ?? 0) : 1
  if (d.default_slot && !slotTouched.value) slot.value = d.default_slot
}

if (props.dish) pick(props.dish)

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
  <Sheet title="Ajouter un repas" :description="dish ? 'Vérifie le moment de la journée, puis enregistre.' : undefined" @close="emit('close')" @submit="save">
    <UFormField label="Moment"><USelect v-model="slot" :items="slotItems" class="w-full" @update:model-value="slotTouched = true" /></UFormField>

    <template v-if="!dish">
      <UFormField v-if="available.length" label="Une portion d'un de tes plats ?">
        <div class="flex flex-col divide-y divide-default rounded-lg bg-muted px-3">
          <button v-for="d in available" :key="d.id" type="button" class="flex items-baseline justify-between gap-3 py-2.5 text-left" @click="pick(d)">
            <b class="text-highlighted">{{ d.name }}</b>
            <span class="text-sm num" :class="d.kind === 'batch' && (d.portions_left ?? 0) <= 1 ? 'text-error' : 'text-muted'">
              {{ fmt(d.kcal) }} kcal · {{ d.kind === 'batch' ? `${fmtPortions(d.portions_left ?? 0)} portion(s)` : 'récurrent' }}
            </span>
          </button>
        </div>
      </UFormField>
      <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <UFormField label="Nom"><UInput v-model="f.name" maxlength="80" class="w-full" /></UFormField>
        <UFormField label="Description"><UInput v-model="f.description" class="w-full" /></UFormField>
      </div>
      <div class="grid grid-cols-2 gap-3 sm:grid-cols-4">
        <UFormField label="kcal"><UInput v-model="f.kcal" type="number" inputmode="numeric" min="0" class="w-full" /></UFormField>
        <UFormField label="Protéines g"><UInput v-model="f.protein" type="number" inputmode="decimal" min="0" step="0.1" class="w-full" /></UFormField>
        <UFormField label="Glucides g"><UInput v-model="f.carbs" type="number" inputmode="decimal" min="0" step="0.1" class="w-full" /></UFormField>
        <UFormField label="Lipides g"><UInput v-model="f.fat" type="number" inputmode="decimal" min="0" step="0.1" class="w-full" /></UFormField>
      </div>
      <UFormField label="Note"><UInput v-model="f.note" placeholder="ex. portion estimée à 350 g" class="w-full" /></UFormField>
    </template>

    <div v-else class="flex flex-wrap items-center justify-between gap-3 rounded-lg bg-muted p-3">
      <div>
        <div class="font-bold text-highlighted">{{ dish.name }}</div>
        <div class="text-sm text-muted num">{{ fmt(dish.kcal * qty) }} kcal · P {{ fmt1(dish.protein * qty) }} · G {{ fmt1(dish.carbs * qty) }} · L {{ fmt1(dish.fat * qty) }}</div>
      </div>
      <UFieldGroup>
        <UButton color="neutral" variant="soft" icon="i-iconoir-minus" aria-label="Une demi-portion de moins" :disabled="qty <= 0.5" @click="qty -= 0.5" />
        <UButton color="neutral" variant="soft" class="num min-w-12 justify-center" tabindex="-1">{{ fmtPortions(qty) }}</UButton>
        <UButton color="neutral" variant="soft" icon="i-iconoir-plus" aria-label="Une demi-portion de plus" :disabled="qty + 0.5 > maxQty" @click="qty += 0.5" />
      </UFieldGroup>
      <UButton variant="link" @click="dish = null">Autre chose</UButton>
    </div>

    <UAlert v-if="error" color="error" variant="soft" :title="error" icon="i-iconoir-warning-circle" />
    <template #actions="{ form }">
      <UButton type="submit" :form="form" :loading="busy">Enregistrer</UButton>
    </template>
  </Sheet>
</template>
