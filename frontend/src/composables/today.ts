import { onBeforeUnmount, onMounted, readonly, ref } from 'vue'
import { today } from '../format'
import { changed } from './revision'

const current = ref(today())
/** Today's date in the browser, kept current so the views follow midnight. */
export const now = readonly(current)

/** Follows midnight; true when the date changed (views watching `now` then reload). */
function tick() {
  const t = today()
  if (t === current.value) return false
  current.value = t
  return true
}

/** Installed once by the app shell: checks the date every minute, and reloads the views when the
 * tab comes back (the agent logs entries through MCP meanwhile). */
export function useTodayTicker() {
  function onVisible() {
    if (document.visibilityState === 'visible' && !tick()) changed()
  }
  let timer: ReturnType<typeof setInterval> | undefined
  onMounted(() => {
    document.addEventListener('visibilitychange', onVisible)
    timer = setInterval(tick, 60_000)
  })
  onBeforeUnmount(() => {
    document.removeEventListener('visibilitychange', onVisible)
    clearInterval(timer)
  })
}
