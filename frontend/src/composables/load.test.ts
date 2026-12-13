import { describe, expect, it } from 'vitest'
import { effectScope, nextTick, ref } from 'vue'
import { ApiError } from '../api'
import { changed } from './revision'
import { useLatestLoad } from './load'

// A fetch whose responses are resolved by hand, in any order.
function deferred() {
  const pending: { resolve: (v: number) => void; reject: (e: unknown) => void }[] = []
  let n = 0
  const fetch = () => {
    const id = ++n
    return new Promise<number>((resolve, reject) => pending.push({ resolve: () => resolve(id), reject }))
  }
  return { fetch, pending }
}
const flush = () => new Promise((r) => setTimeout(r))

describe('useLatestLoad', () => {
  it('ignores a response overtaken by a newer request', async () => {
    const { fetch, pending } = deferred()
    const applied: number[] = []
    const scope = effectScope()
    const { loading } = scope.run(() => useLatestLoad(fetch, (v) => applied.push(v)))!
    changed()
    await nextTick()
    expect(pending).toHaveLength(2)
    expect(loading.value).toBe(true)
    pending[1].resolve(0) // the newer one first
    await flush()
    expect(loading.value).toBe(false)
    pending[0].resolve(0) // the older one last: dropped
    await flush()
    expect(applied).toEqual([2])
    scope.stop()
  })

  it('reloads when a source changes, and keeps only the latest error', async () => {
    const { fetch, pending } = deferred()
    const src = ref(1)
    const applied: number[] = []
    const scope = effectScope()
    const { error } = scope.run(() => useLatestLoad(fetch, (v) => applied.push(v), [src]))!
    src.value = 2
    await nextTick()
    pending[1].reject(new TypeError('Failed to fetch'))
    await flush()
    expect(error.value).toBe("Impossible de joindre l'API.")
    pending[0].reject(new ApiError(500, 'ancienne')) // stale failure, settled last: not shown
    await flush()
    expect(error.value).toBe("Impossible de joindre l'API.")
    changed()
    await nextTick()
    pending[2].resolve(0)
    await flush()
    expect(error.value).toBe('')
    expect(applied).toEqual([3])
    scope.stop()
  })
})
