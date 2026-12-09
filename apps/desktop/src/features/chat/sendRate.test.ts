import { expect, test, vi } from 'vitest'
import { createSendRate } from './sendRate'

test("a hold respects recent manual and repeated sends across the same viewer's rooms", () => {
  const allow = createSendRate()
  const clock = vi.spyOn(performance, 'now').mockReturnValue(0)
  try {
    expect(allow('viewer', 'pond', 'once')).toBe(true)
    expect(allow('viewer', 'pond', 'repeat')).toBe(false)

    for (let i = 1; i < 20; i++) {
      clock.mockReturnValue(i * 1000)
      expect(allow('viewer', 'pond', 'repeat')).toBe(true)
    }

    expect(allow('viewer', 'fern', 'repeat')).toBe(false)
    expect(allow('other', 'fern', 'repeat')).toBe(true)
    clock.mockReturnValue(30_000)
    expect(allow('viewer', 'fern', 'repeat')).toBe(true)
  } finally {
    clock.mockRestore()
  }
})
