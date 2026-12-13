import { ref, watch, type WatchSource } from 'vue'
import { errorMessage } from '../api'
import { revision } from './revision'

/**
 * Loads a view's data now, whenever one of `sources` changes and after every save (`revision`).
 * Only the latest request is applied: a slower, older response never overwrites a newer one.
 * `fetch` reads its inputs synchronously, so each request sees the sources of its own trigger.
 */
export function useLatestLoad<T>(fetch: () => Promise<T>, apply: (data: T) => void, sources: WatchSource[] = []) {
  const error = ref('')
  const loading = ref(false)
  let latest = 0
  async function reload() {
    const req = ++latest
    loading.value = true
    try {
      const data = await fetch()
      if (req !== latest) return
      apply(data)
      error.value = ''
    } catch (e) {
      if (req === latest) error.value = errorMessage(e)
    } finally {
      if (req === latest) loading.value = false
    }
  }
  watch([...sources, revision], reload, { immediate: true })
  return { error, loading, reload }
}
