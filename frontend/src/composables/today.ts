import { onBeforeUnmount, onMounted, readonly, ref } from 'vue'
import { today } from '../format'
import { changed } from './revision'

const current = ref(today())
/** Today's date in the browser, kept current so the views follow midnight. */
export const now = readonly(current)

/** Follows midnight (views watching `now` then reload). */
function tick() {
  const t = today()
  if (t !== current.value) current.value = t
}

/** Installed once by the app shell: checks the date every minute, and reloads the views when the
 * tab comes back (the agent logs entries through MCP meanwhile). */
export function useTodayTicker() {
  function onVisible() {
    if (document.visibilityState !== 'visible') return
    // Both synchronous: a view watching `now` and `revision` reloads once. Always bumped: a view
    // on a fixed date (or Plats) does not watch `now`.
    tick()
    changed()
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
