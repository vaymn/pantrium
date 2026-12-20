import { describe, expect, it } from 'vitest'
import { bodyFat, circumferences, signedChange } from './measurements'

describe('signedChange', () => {
  const waist = circumferences[0]!
  it('writes cm with a sign', () => {
    expect(signedChange(-1.5, waist)).toBe('−1,5 cm')
    expect(signedChange(0.04, waist)).toBe('±0 cm')
    expect(signedChange(2, waist)).toBe('+2 cm')
  })
  it('writes body fat in points', () => {
    expect(signedChange(-1.2, bodyFat)).toBe('−1,2 point')
    expect(signedChange(2.04, bodyFat)).toBe('+2 points')
  })
})
