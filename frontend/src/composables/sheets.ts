import { onScopeDispose, ref, type Ref } from 'vue'
import { router } from '../router'

// Every sheet state of the mounted components, with the value meaning "closed".
const sheets = new Set<{ state: Ref<unknown>; closed: unknown }>()

/** A sheet's state (which item it edits, which form...), `closed` when none is open. Back /
 * forward closes it instead of changing the view under it. Dropped when the component unmounts. */
export function useSheet<T>(closed: T): Ref<T> {
  const state = ref(closed) as Ref<T>
  const entry = { state: state as Ref<unknown>, closed }
  sheets.add(entry)
  onScopeDispose(() => sheets.delete(entry))
  return state
}

/** Closes every open sheet; true if one was open. */
export function closeAllSheets() {
  let any = false
  for (const s of sheets) {
    if (s.state.value === s.closed) continue
    s.state.value = s.closed
    any = true
  }
  return any
}

// Back / forward while a form is open closes the form (a meal being added would otherwise land on
// the day navigated to).
router.beforeEach(() => !closeAllSheets())
