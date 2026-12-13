import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { effectScope } from 'vue'
import { ApiError } from '../api'
import { useDeleteConfirm, useSubmit } from './submit'

describe('useSubmit', () => {
  it('shows the API message, a fallback otherwise, and ignores a double submit', async () => {
    const { busy, error, run } = useSubmit()
    let release!: () => void
    const done = vi.fn()
    const first = run(() => new Promise<void>((r) => (release = r)), done)
    expect(busy.value).toBe(true)
    const second = vi.fn(async () => 1)
    expect(await run(second)).toBe(false) // second submit while busy: not run, no error
    expect(second).not.toHaveBeenCalled()
    expect(error.value).toBe('')
    release()
    expect(await first).toBe(true)
    expect(done).toHaveBeenCalledOnce()
    expect(busy.value).toBe(false)
    expect(await run(() => Promise.reject(new ApiError(422, 'kcal invalide')), done)).toBe(false)
    expect(done).toHaveBeenCalledOnce() // not called on failure
    expect(error.value).toBe('kcal invalide')
    await run(() => Promise.reject(new TypeError('Failed to fetch')))
    expect(error.value).toBe('Échec, réessaie.')
    await run(async () => 0)
    expect(error.value).toBe('')
  })
})

describe('useDeleteConfirm', () => {
  beforeEach(() => vi.useFakeTimers())
  afterEach(() => vi.useRealTimers())

  it('arms, runs on the second click, and disarms after the delay', async () => {
    const { armed, confirm } = useDeleteConfirm(3000)
    const action = vi.fn()
    await confirm(action)
    expect(armed.value).toBe(true)
    vi.advanceTimersByTime(3000)
    expect(armed.value).toBe(false)
    await confirm(action)
    expect(action).not.toHaveBeenCalled()
    await confirm(action)
    expect(action).toHaveBeenCalledOnce()
  })

  it('keeps the button armed while the action runs, even past the delay', async () => {
    const { armed, confirm } = useDeleteConfirm(3000)
    await confirm(() => {})
    vi.advanceTimersByTime(2900)
    let release!: () => void
    const running = confirm(() => new Promise<void>((r) => (release = r)))
    vi.advanceTimersByTime(1000) // the first click's timer would have fired here
    expect(armed.value).toBe(true)
    release()
    await running
    expect(armed.value).toBe(false)
  })

  it('disarms after a failed delete', async () => {
    const { armed, confirm } = useDeleteConfirm(3000)
    await confirm(() => {})
    await expect(confirm(() => Promise.reject(new Error('boom')))).rejects.toThrow('boom')
    expect(armed.value).toBe(false)
  })

  it('clears its timer when the component goes away', async () => {
    const scope = effectScope()
    await scope.run(() => useDeleteConfirm(3000))!.confirm(() => {})
    expect(vi.getTimerCount()).toBe(1)
    scope.stop()
    expect(vi.getTimerCount()).toBe(0)
  })
})
