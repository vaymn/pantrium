<script setup lang="ts">
// Full-screen cooking mode: the ingredients to check, then one step at a time, then "Terminé"
// which offers to cook the dish. Keeps the screen on when the browser allows it. The position and
// the checked ingredients are kept for the browser session, per recipe.
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue'
import type { Recipe } from '../api'
import { cookingKey, forgetCooking } from '../cooking'
import { fmtPortions } from '../format'

const props = defineProps<{
  recipe: Recipe
  portions: number
  /** Display quantity of an ingredient for the chosen portions; null = the whole quantity. */
  qty: (ingredientId: string, quantity: number | null) => string
  canCook: boolean
  busy: boolean
  /** Error of the last cook attempt, shown on the last page. */
  error: string
}>()
const emit = defineEmits<{ close: []; cook: [] }>()

const steps = computed(() => props.recipe.steps)
// -1 = ingredients, 0..n-1 = steps, n = done.
const at = ref(-1)
// Checked ingredient lines, by position in the recipe.
const checked = reactive<Record<number, boolean>>({})
const key = cookingKey(props.recipe.id)
// Saved progress only applies to the same steps and ingredients.
const signature = JSON.stringify([props.recipe.items.map((i) => i.ingredient_id), steps.value.map((s) => s.text)])
try {
  const saved = JSON.parse(sessionStorage.getItem(key) ?? 'null')
  if (saved?.sig === signature) {
    if (typeof saved.at === 'number') at.value = Math.min(Math.max(saved.at, -1), steps.value.length)
    for (const [n, v] of Object.entries(saved.checked ?? {})) if (Number(n) < props.recipe.items.length) checked[Number(n)] = v === true
  }
} catch {
  /* no storage: start over */
}
watch([at, checked], () => {
  try {
    sessionStorage.setItem(key, JSON.stringify({ sig: signature, at: at.value, checked }))
  } catch {
    /* ignore */
  }
})

const go = (by: number) => (at.value = Math.min(Math.max(at.value + by, -1), steps.value.length))
// Screen readers hear the new step: focus moves to its text.
const content = ref<HTMLElement | null>(null)
watch(at, () => nextTick(() => content.value?.focus()))
const label = computed(() =>
  at.value < 0 ? 'Ingrédients' : at.value >= steps.value.length ? 'Terminé' : `Étape ${at.value + 1} / ${steps.value.length}`,
)
// 100 % only on the last page.
const progress = computed(() => ((at.value + 1) / (steps.value.length + 1)) * 100)

function onKey(e: KeyboardEvent) {
  if (e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return
  const t = e.target
  if ((t instanceof HTMLInputElement && t.type !== 'checkbox') || t instanceof HTMLTextAreaElement || (t instanceof HTMLElement && t.isContentEditable)) return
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
type Lock = { released: boolean; release: () => Promise<void>; addEventListener: (t: 'release', f: () => void) => void }
let lock: Lock | null = null
let alive = true
async function keepAwake() {
  const wl = (navigator as Navigator & { wakeLock?: { request: (t: 'screen') => Promise<Lock> } }).wakeLock
  if (!wl || document.visibilityState !== 'visible' || (lock && !lock.released)) return
  try {
    const l = await wl.request('screen')
    if (!alive) return void l.release().catch(() => {})
    lock = l
    l.addEventListener('release', () => lock === l && (lock = null))
  } catch {
    /* refused or unsupported: the screen may sleep */
  }
}
const onVisible = () => document.visibilityState === 'visible' && keepAwake()
onMounted(() => {
  window.addEventListener('keydown', onKey)
  document.addEventListener('visibilitychange', onVisible)
  keepAwake()
})
onBeforeUnmount(() => {
  alive = false
  window.removeEventListener('keydown', onKey)
  document.removeEventListener('visibilitychange', onVisible)
  lock?.release().catch(() => {})
})
</script>

<template>
  <UModal :open="true" fullscreen :title="recipe.name" :description="label" @update:open="(v: boolean) => !v && emit('close')">
    <template #body>
      <div class="cooking" @touchstart.passive="touchStart" @touchend.passive="touchEnd" @touchcancel="touch = null">
        <UProgress :model-value="progress" size="sm" aria-hidden="true" />
        <p class="text-sm font-semibold text-primary" aria-hidden="true">{{ label }} · {{ fmtPortions(portions) }} portions</p>

        <section v-if="at < 0" class="flex flex-col gap-1">
          <label v-for="(it, n) in recipe.items" :key="n" class="cookcheck">
            <UCheckbox v-model="checked[n]" />
            <span :class="{ 'line-through text-muted': checked[n] }">{{ it.ingredient }}</span>
            <b class="num">{{ qty(it.ingredient_id, it.quantity) }}</b>
          </label>
          <p v-if="!recipe.items.length" class="text-muted">Aucun ingrédient.</p>
        </section>

        <section v-else-if="at < steps.length" class="flex flex-col gap-4">
          <p ref="content" tabindex="-1" class="cookstep outline-none" :aria-label="`${label} : ${steps[at]!.text}`">{{ steps[at]!.text }}</p>
          <ul v-if="steps[at]!.items.length" class="flex flex-col gap-1 text-lg">
            <li v-for="(i, k) in steps[at]!.items" :key="k" class="qtyrow">
              <span>{{ i.ingredient }}</span><b class="num">{{ qty(i.ingredient_id, i.quantity) }}</b>
            </li>
          </ul>
        </section>

        <section v-else class="flex flex-col items-start gap-4">
          <p ref="content" tabindex="-1" class="cookstep outline-none">C'est prêt !</p>
          <p v-if="canCook" class="text-muted">Ajouter {{ fmtPortions(portions) }} portions à tes plats, pour les manger ensuite ?</p>
          <UAlert v-if="error" color="error" variant="soft" :title="error" icon="i-iconoir-warning-circle" />
          <UButton v-if="canCook" size="xl" icon="i-iconoir-fire-flame" :loading="busy" @click="emit('cook')">Je cuisine {{ fmtPortions(portions) }} portions</UButton>
        </section>
      </div>
    </template>
    <template #footer>
      <div class="mx-auto flex w-full max-w-2xl gap-3">
        <UButton size="xl" color="neutral" variant="soft" icon="i-iconoir-nav-arrow-left" class="flex-1 justify-center" :disabled="at < 0" @click="go(-1)">Précédente</UButton>
        <UButton v-if="at < steps.length" size="xl" trailing-icon="i-iconoir-nav-arrow-right" class="flex-1 justify-center" @click="go(1)">{{ at === steps.length - 1 ? 'Terminé' : 'Suivante' }}</UButton>
        <UButton v-else size="xl" color="neutral" variant="soft" icon="i-iconoir-xmark" class="flex-1 justify-center" @click="forgetCooking(recipe.id); emit('close')">Quitter</UButton>
      </div>
    </template>
  </UModal>
</template>
