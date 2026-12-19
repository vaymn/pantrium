import { describe, expect, it } from 'vitest'
import { dec } from './numbers'

describe('dec', () => {
  it('reads a French decimal comma or a dot', () => {
    expect(dec('82,5')).toBe(82.5)
    expect(dec(' 90.4 ')).toBe(90.4)
    expect(dec('90')).toBe(90)
  })
  it('is NaN when blank or not a number', () => {
    expect(dec('')).toBeNaN()
    expect(dec('  ')).toBeNaN()
    expect(dec('abc')).toBeNaN()
    expect(dec('1,2,3')).toBeNaN()
  })
})
