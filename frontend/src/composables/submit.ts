import { getCurrentScope, onScopeDispose, ref } from 'vue'
import { errorMessage } from '../api'

/**
 * Busy flag and error message of a form. `run(action, done?)` ignores a second submit while one
 * is in flight (every button of the form shares the flag), then calls `done` with the result.
 * A failure of either shows the API's message, or `fallback` for anything else (API not reached,
 * a bug). Resolves to whether it succeeded.
 */
export function useSubmit(fallback = 'Échec, réessaie.') {
  const busy = ref(false)
  const error = ref('')
  async function run<T>(action: () => Promise<T>, done?: (result: T) => void): Promise<boolean> {
    if (busy.value) return false
    busy.value = true
    error.value = ''
    try {
      const result = await action()
      done?.(result)
      return true
    } catch (e) {
      error.value = errorMessage(e, fallback)
      return false
    } finally {
      busy.value = false
    }
  }
  return { busy, error, run }
}

/**
 * Two-click delete: the first click arms the button ("Confirmer") for `ms`, the second runs the
 * action. The button stays armed while the action runs and disarms after it, failed or not (a
 * retry asks again); the timer never outlives the component.
 */
export function useDeleteConfirm(ms = 3000) {
  const armed = ref(false)
  let timer: ReturnType<typeof setTimeout> | undefined
  const stop = () => {
    clearTimeout(timer)
    timer = undefined
  }
  async function confirm(action: () => unknown) {
    stop()
    if (!armed.value) {
      armed.value = true
      timer = setTimeout(() => (armed.value = false), ms)
      return
    }
    try {
      await action()
    } finally {
      armed.value = false
    }
  }
  if (getCurrentScope()) onScopeDispose(stop)
  return { armed, confirm }
}
