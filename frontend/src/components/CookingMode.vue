<script setup lang="ts">
// Full-screen cooking mode: the ingredients to check, then one step at a time, then "Terminé"
// which offers to cook the dish. Keeps the screen on when the browser allows it. The position and
// the checked ingredients are kept for the browser session, per recipe.
import { computed, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue'
import type { Recipe } from '../api'
import { fmtPortions } from '../format'

const props = defineProps<{
  recipe: Recipe
  portions: number
  /** Display quantity of an ingredient for the chosen portions; grams null = the whole quantity. */
  qty: (ingredientId: string, grams: number | null) => string
  canCook: boolean
  busy: boolean
}>()
const emit = defineEmits<{ close: []; cook: [] }>()

const steps = computed(() => props.recipe.steps)
// -1 = ingredients, 0..n-1 = steps, n = done.
const at = ref(-1)
const checked = reactive<Record<string, boolean>>({})
const key = `pantrium:cooking:${props.recipe.id}`
try {
  const saved = JSON.parse(sessionStorage.getItem(key) ?? 'null')
  if (saved && typeof saved.at === 'number') at.value = Math.min(Math.max(saved.at, -1), steps.value.length)
  if (saved?.checked) Object.assign(checked, saved.checked)
} catch {
  /* no storage: start over */
}
watch([at, checked], () => {
  try {
    sessionStorage.setItem(key, JSON.stringify({ at: at.value, checked }))
  } catch {
    /* ignore */
  }
})

// Finished: the next opening starts over.
function forget() {
  try {
    sessionStorage.removeItem(key)
  } catch {
    /* ignore */
  }
}
const finish = (cook: boolean) => {
  forget()
  if (cook) emit('cook')
  else emit('close')
}
const go = (by: number) => (at.value = Math.min(Math.max(at.value + by, -1), steps.value.length))
const label = computed(() =>
  at.value < 0 ? 'Ingrédients' : at.value >= steps.value.length ? 'Terminé' : `Étape ${at.value + 1} / ${steps.value.length}`,
)
const progress = computed(() => (steps.value.length ? Math.max(0, Math.min(at.value + 1, steps.value.length)) / steps.value.length : 1) * 100)

function onKey(e: KeyboardEvent) {
  if (e.target instanceof HTMLInputElement && e.target.type !== 'checkbox') return
  if (e.key === 'ArrowRight') go(1)
  else if (e.key === 'ArrowLeft') go(-1)
}
// Horizontal swipe: left = next, right = previous.
let touch: { x: number; y: number } | null = null
const touchStart = (e: TouchEvent) => (touch = { x: e.touches[0]!.clientX, y: e.touches[0]!.clientY })
function touchEnd(e: TouchEvent) {
  if (!touch) return
  const dx = e.changedTouches[0]!.clientX - touch.x
  const dy = e.changedTouches[0]!.clientY - touch.y
  touch = null
  if (Math.abs(dx) > 60 && Math.abs(dx) > 2 * Math.abs(dy)) go(dx < 0 ? 1 : -1)
}

// Screen wake lock, taken again when the page becomes visible (browsers drop it when hidden).
let lock: { release: () => Promise<void> } | null = null
async function keepAwake() {
  try {
    const wl = (navigator as Navigator & { wakeLock?: { request: (t: 'screen') => Promise<{ release: () => Promise<void> }> } }).wakeLock
    if (wl && document.visibilityState === 'visible') lock = await wl.request('screen')
  } catch {
    lock = null
  }
}
const onVisible = () => document.visibilityState === 'visible' && keepAwake()
onMounted(() => {
  window.addEventListener('keydown', onKey)
  document.addEventListener('visibilitychange', onVisible)
  keepAwake()
})
onBeforeUnmount(() => {
  window.removeEventListener('keydown', onKey)
  document.removeEventListener('visibilitychange', onVisible)
  lock?.release().catch(() => {})
})
</script>

<template>
  <UModal :open="true" fullscreen :title="recipe.name" :description="label" @update:open="(v: boolean) => !v && emit('close')">
    <template #body>
      <div class="cooking" @touchstart.passive="touchStart" @touchend="touchEnd">
        <UProgress :model-value="progress" size="sm" aria-hidden="true" />
        <p class="text-sm font-semibold text-primary" aria-live="polite">{{ label }} · {{ fmtPortions(portions) }} portions</p>

        <section v-if="at < 0" class="flex flex-col gap-1">
          <label v-for="it in recipe.items" :key="it.ingredient_id" class="cookcheck">
            <UCheckbox v-model="checked[it.ingredient_id]" />
            <span :class="{ 'line-through text-muted': checked[it.ingredient_id] }">{{ it.ingredient }}</span>
            <b class="num">{{ qty(it.ingredient_id, it.grams) }}</b>
          </label>
          <p v-if="!recipe.items.length" class="text-muted">Aucun ingrédient.</p>
        </section>

        <section v-else-if="at < steps.length" class="flex flex-col gap-4">
          <p class="cookstep">{{ steps[at]!.text }}</p>
          <ul v-if="steps[at]!.items.length" class="flex flex-col gap-1 text-lg">
            <li v-for="i in steps[at]!.items" :key="i.ingredient_id" class="qtyrow">
              <span>{{ i.ingredient }}</span><b class="num">{{ qty(i.ingredient_id, i.grams) }}</b>
            </li>
          </ul>
        </section>

        <section v-else class="flex flex-col items-start gap-4">
          <p class="cookstep">C'est prêt !</p>
          <p v-if="canCook" class="text-muted">Ajouter {{ fmtPortions(portions) }} portions à tes plats, pour les manger ensuite ?</p>
          <UButton v-if="canCook" size="xl" icon="i-iconoir-fire-flame" :loading="busy" @click="finish(true)">Je cuisine {{ fmtPortions(portions) }} portions</UButton>
        </section>
      </div>
    </template>
    <template #footer>
      <div class="mx-auto flex w-full max-w-2xl gap-3">
        <UButton size="xl" color="neutral" variant="soft" icon="i-iconoir-nav-arrow-left" class="flex-1 justify-center" :disabled="at < 0" @click="go(-1)">Précédente</UButton>
        <UButton v-if="at < steps.length" size="xl" trailing-icon="i-iconoir-nav-arrow-right" class="flex-1 justify-center" @click="go(1)">{{ at === steps.length - 1 ? 'Terminé' : 'Suivante' }}</UButton>
        <UButton v-else size="xl" color="neutral" variant="soft" icon="i-iconoir-xmark" class="flex-1 justify-center" @click="finish(false)">Quitter</UButton>
      </div>
    </template>
  </UModal>
</template>
