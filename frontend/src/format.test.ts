import { describe, expect, it } from 'vitest'
import { deletedIn } from './format'

describe('deletedIn', () => {
  const from = Date.parse('2026-12-26T12:00:00Z')
  it.each([
    [48, 'supprimé dans 2\u00a0jours'],
    [36.5, 'supprimé dans 2\u00a0jours'],
    [30, 'supprimé dans 1\u00a0jour'],
    [23, 'supprimé dans 23\u00a0h'],
    [0.2, 'supprimé dans 1\u00a0h'],
    [-0.5, "supprimé d'ici une heure"],
  ])('%d h ahead', (hours, text) => {
    expect(deletedIn(new Date(from + hours * 3_600_000).toISOString(), from)).toBe(text)
  })
})
