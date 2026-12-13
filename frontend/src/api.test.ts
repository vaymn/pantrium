import { afterEach, describe, expect, it, vi } from 'vitest'
import { api, ApiError, setMustChangePasswordHandler } from './api'

const respond = (status: number, body: unknown) =>
  vi.stubGlobal('fetch', vi.fn(async () => new Response(JSON.stringify(body), { status, headers: { 'content-type': 'application/json' } })))

describe('api errors', () => {
  afterEach(() => vi.unstubAllGlobals())

  it('reports a forced password change once, centrally, and keeps the body', async () => {
    const handler = vi.fn()
    setMustChangePasswordHandler(handler)
    respond(403, { error: 'mot de passe à changer', must_change_password: true })
    const e = await api.goals().catch((x) => x)
    expect(e).toBeInstanceOf(ApiError)
    expect(e.body.must_change_password).toBe(true)
    expect(handler).toHaveBeenCalledOnce()
    respond(403, { error: 'interdit' }) // another 403: not a password change
    await api.goals().catch(() => {})
    expect(handler).toHaveBeenCalledOnce()
  })
})
