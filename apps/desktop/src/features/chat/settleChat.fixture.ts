import { flushPromises } from '@vue/test-utils'
import { vi } from 'vitest'
import { defaultMessageQueueDelayMs } from '../settings/chatTiming'

export async function settleChat() {
  await flushPromises()
  if (vi.isFakeTimers()) await vi.advanceTimersByTimeAsync(defaultMessageQueueDelayMs)
  else await new Promise((resolve) => setTimeout(resolve, defaultMessageQueueDelayMs + 1))
  await flushPromises()
}
