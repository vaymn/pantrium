import { ref } from 'vue'

/**
 * True once the web fonts have loaded. Components whose layout is measured at mount (the active
 * tab pill of UTabs) re-key on it so they measure the final font, not the fallback.
 */
export const fontsReady = ref(typeof document === 'undefined' || !document.fonts)
document.fonts?.ready.then(() => (fontsReady.value = true))
