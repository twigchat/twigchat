import { describe, expect, it } from 'vitest'
import { samePaint } from './chat-paint-stability.mjs'

describe('paint stability comparison', () => {
  it('accepts the single antialias pixel variation captured on the Windows runner', () => {
    expect(samePaint(Buffer.from([215, 157, 99, 255]), Buffer.from([210, 155, 101, 255]))).toBe(
      true,
    )
  })

  it('rejects a one-pixel shift of a high-contrast text edge', () => {
    const before = Buffer.from([23, 23, 23, 255, 240, 240, 240, 255, 23, 23, 23, 255])
    const shifted = Buffer.from([23, 23, 23, 255, 23, 23, 23, 255, 240, 240, 240, 255])
    expect(samePaint(before, shifted)).toBe(false)
  })

  it('rejects small color changes spread across more than one pixel', () => {
    const before = Buffer.from([215, 157, 99, 255, 215, 157, 99, 255])
    const after = Buffer.from([210, 155, 101, 255, 210, 155, 101, 255])
    expect(samePaint(before, after)).toBe(false)
  })

  it('rejects a changed artwork color even when only one pixel changes', () => {
    expect(samePaint(Buffer.from([215, 157, 99, 255]), Buffer.from([80, 112, 144, 255]))).toBe(
      false,
    )
  })
})
