import { mount } from '@vue/test-utils'
import { expect, test, vi } from 'vitest'
import LiveChat from './LiveChat.vue'
import { createConversation, type SendOutcome } from './conversation'
import { draftField } from './draftField.fixture'

const failures = [
  { kind: 'dropped' },
  { kind: 'rejected', reason: 'Slow mode is active.' },
  { kind: 'held', reason: 'Held by moderation.' },
  { kind: 'cooldown', reason: 'Wait before sending again.' },
  { kind: 'unknown' },
  new Error('Connection interrupted'),
] satisfies (SendOutcome | Error)[]

test.each([
  { platform: 'twitch', gesture: 'Ctrl+Enter' },
  { platform: 'twitch', gesture: 'button' },
  { platform: 'kick', gesture: 'Ctrl+Enter' },
  { platform: 'kick', gesture: 'button' },
] as const)(
  '$platform stops a held $gesture after a permission denial and keeps its draft and reader',
  async ({ platform, gesture }) => {
    vi.useFakeTimers()
    const send = vi.fn(async (): Promise<SendOutcome> => ({
      kind: 'permission-denied',
      reason: 'Permission denied.',
    }))
    const room = createConversation('pond', send)
    room.receive({ kind: 'joined' })
    const view = mount(LiveChat, {
      props: {
        conversation: room,
        access: {
          kind: 'viewer',
          platform,
          viewerId: 'viewer',
          viewerLogin: 'pondkeeper',
          generation: 0,
        },
      },
    })
    try {
      await draftField(view).fill('keep this draft')
      if (gesture === 'Ctrl+Enter')
        await view.get('[role="textbox"]').trigger('keydown', { key: 'Enter', ctrlKey: true })
      else
        await view.get('[aria-label="Send message"]').trigger('pointerdown', {
          isPrimary: true,
          button: 0,
          pointerId: 1,
        })
      await vi.advanceTimersByTimeAsync(4500)
      expect(send).toHaveBeenCalledTimes(1)
      expect(room.draft).toBe('keep this draft')
      expect(room.status).toBe('joined')
      expect(room.restricted).toBe(false)
      expect(view.get('.toast').text()).toContain('Permission denied.')
      expect(draftField(view).readOnly).toBe(false)
      // A new explicit gesture can retry after permissions change.
      await view.get('[aria-label="Send message"]').trigger('click')
      await vi.advanceTimersByTimeAsync(0)
      expect(send).toHaveBeenCalledTimes(2)
    } finally {
      view.unmount()
      vi.useRealTimers()
    }
  },
)

test.each([
  { platform: 'twitch', gesture: 'Ctrl+Enter' },
  { platform: 'twitch', gesture: 'button' },
  { platform: 'kick', gesture: 'Ctrl+Enter' },
  { platform: 'kick', gesture: 'button' },
] as const)(
  '$platform keeps a held $gesture sending through failures and notices until release',
  async ({ platform, gesture }) => {
    vi.useFakeTimers()
    const send = vi.fn(async (): Promise<SendOutcome> => {
      const failure = failures[send.mock.calls.length - 1]
      if (failure instanceof Error) throw failure
      return (
        failure ?? {
          kind: 'accepted',
          id: `sent-${send.mock.calls.length}`,
          senderId: 'viewer',
          senderName: 'PondKeeper',
          text: 'keep sending',
        }
      )
    })
    const room = createConversation('pond', send)
    room.receive({ kind: 'joined' })
    const view = mount(LiveChat, {
      props: {
        conversation: room,
        access: {
          kind: 'viewer',
          platform,
          viewerId: 'viewer',
          viewerLogin: 'pondkeeper',
          generation: 0,
        },
      },
    })
    try {
      await draftField(view).fill('keep sending')
      if (gesture === 'Ctrl+Enter')
        await view.get('[role="textbox"]').trigger('keydown', { key: 'Enter', ctrlKey: true })
      else
        await view.get('[aria-label="Send message"]').trigger('pointerdown', {
          isPrimary: true,
          button: 0,
          pointerId: 1,
        })
      await vi.advanceTimersByTimeAsync(450)
      expect(send).toHaveBeenCalledTimes(1)
      expect(view.find('.toast').exists()).toBe(false)

      // Do not release or press the keys again after any of these responses.
      for (let count = 2; count <= failures.length + 2; count++) {
        await vi.advanceTimersByTimeAsync(1500)
        expect(send).toHaveBeenCalledTimes(count)
        expect(room.draft).toBe('keep sending')
        if (count === 2) expect(view.get('.toast').text()).toContain('Slow mode is active.')
      }
      window.dispatchEvent(
        gesture === 'Ctrl+Enter'
          ? new KeyboardEvent('keyup', { key: 'Enter' })
          : Object.assign(new Event('pointerup'), { pointerId: 1 }),
      )
      await vi.advanceTimersByTimeAsync(4500)
      expect(send).toHaveBeenCalledTimes(failures.length + 2)
    } finally {
      view.unmount()
      vi.useRealTimers()
    }
  },
)

test.each(['twitch', 'kick'] as const)(
  '%s silently discards a failed ordinary send instead of restoring the draft',
  async (platform) => {
    const room = createConversation('pond', async () => ({ kind: 'dropped' }))
    room.receive({ kind: 'joined' })
    const view = mount(LiveChat, {
      props: {
        conversation: room,
        access: {
          kind: 'viewer',
          platform,
          viewerId: 'viewer',
          viewerLogin: 'pondkeeper',
          generation: 0,
        },
      },
    })
    try {
      await draftField(view).fill('send once')
      await room.prepareSend()!('once')
      expect(room.draft).toBe('')
      expect(room.notice).toBe('')
      expect(view.find('.toast').exists()).toBe(false)
      expect(room.messages).toHaveLength(0)
    } finally {
      view.unmount()
    }
  },
)
