import { flushPromises, mount } from '@vue/test-utils'
import { expect, test, vi } from 'vitest'
import LiveChat from './LiveChat.vue'
import { createConversation, type SendOutcome } from './conversation'
import { draftField } from './draftField.fixture'
import { settleChat } from './settleChat.fixture'

test.each(['receipt first', 'echo first'] as const)(
  'an action keeps its sender color with %s',
  async (order) => {
    let confirm!: (outcome: SendOutcome) => void
    const send = vi.fn(
      () =>
        new Promise<SendOutcome>((resolve) => {
          confirm = resolve
        }),
    )
    const room = createConversation('pond', send)
    room.receive({ kind: 'joined' })
    const view = mount(LiveChat, { props: { conversation: room } })
    await draftField(view).fill('/me waves hello')
    await view.get('button[aria-label="Send message"]').trigger('click')
    const action = {
      id: 'action',
      senderId: 'viewer',
      senderName: 'PondKeeper',
      text: 'waves hello',
      action: true,
    }
    const echo = {
      ...action,
      kind: 'message' as const,
      senderColor: '#e6b36d',
      timestamp: '2026-12-08T15:00:00Z',
    }
    if (order === 'echo first') room.receive(echo)
    confirm({ ...action, kind: 'accepted' })
    await flushPromises()
    room.receive(echo)
    await settleChat()

    expect(view.findAll('ol li')).toHaveLength(1)
    const row = view.get('ol li')
    expect(row.classes()).toContain('action')
    expect((row.element as HTMLElement).style.getPropertyValue('--twitch-sender-color')).toBe(
      '#e6b36d',
    )
    expect(row.get('p').text()).toBe('waves hello')
    view.unmount()
  },
)
