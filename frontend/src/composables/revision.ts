import { readonly, ref } from 'vue'

const counter = ref(0)
/** Bumped after every save (and when the tab comes back): views watch it to reload. */
export const revision = readonly(counter)
export function changed() {
  counter.value++
}
