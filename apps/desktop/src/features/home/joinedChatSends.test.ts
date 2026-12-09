import { settleChat } from '../chat/settleChat.fixture'
import { draftField } from '../chat/draftField.fixture'
import { flushPromises } from '@vue/test-utils'
import { expect, test } from 'vitest'
import type { SendOutcome } from '../chat/conversation'
import { invokeCommand, message, openDesktop, pond, timestamp, viewer } from './joinedChats.fixture'

function receipt(id: string, text: string): SendOutcome {
  return { kind: 'accepted', id, text, senderId: viewer.id, senderName: viewer.login }
}

test.each([false, true])(
  'an on-demand chat settles its send across navigation (reopened early = %s)',
  async (early) => {
    const { app, open, feed, receipts, sends } = openDesktop({
      channels: [{ ...pond, keepConnection: false }],
    })
    try {
      await flushPromises()
      await open('pond')
      const retired = feed('pond')
      await draftField(app).fill('from pond')
      await app.get('[aria-label="Send message"]').trigger('click')
      await app.get('[aria-label="Open Home"]').trigger('click')
      retired(message('missed', 'while away'))
      if (early) {
        await open('pond')
        expect(app.get('[aria-label="Send message"]').attributes('disabled')).toBeDefined()
      }
      receipts[0](receipt('sent', 'from pond'))
      await flushPromises()
      if (!early) await open('pond')
      feed('pond')(message('sent', 'from pond', viewer.id))
      await settleChat()
      expect(draftField(app).text).toBe('')
      expect(app.findAll('[data-message-id] p').map((row) => row.text())).toEqual(['from pond'])
      expect(sends()).toHaveLength(1)
    } finally {
      app.unmount()
    }
  },
)

test.each(['receipt', 'echo'])(
  'only the confirmed ID gets personal artwork after switching viewers (%s first)',
  async (first) => {
    const art = (id: string) => ({ id, src: '/' + id, width: 32, height: 32 })
    const { app, open, feed, receipts, changeAccount } = openDesktop({
      emotes: () => ({ Alias: art('channel') }),
      personalEmotes: (id) => (id === viewer.id ? { Alias: art('personal') } : {}),
    })
    const echo = (id: string) => ({
      kind: 'message' as const,
      id,
      text: 'Alias',
      senderId: viewer.id,
      senderName: viewer.login,
      timestamp,
      fragments: [{ kind: 'text' as const, text: 'Alias' }],
    })
    try {
      await flushPromises()
      await open('pond')
      await flushPromises()
      await draftField(app).fill('Alias')
      await app.get('[aria-label="Send message"]').trigger('click')
      feed('pond')(echo('from-web'))
      changeAccount({ kind: 'signed-in', viewer: { id: '27', login: 'other' }, generation: 1 })
      await flushPromises()
      const accept = () => receipts[0]({ kind: 'delivered-after-close', id: 'from-twigchat' })
      if (first === 'receipt') {
        accept()
        await flushPromises()
        expect(app.find('[data-message-id="from-twigchat"]').exists()).toBe(false)
      }
      feed('pond')(echo('from-twigchat'))
      if (first === 'echo') accept()
      await settleChat()
      expect(app.get('[data-message-id="from-web"] p img').attributes('src')).toBe('/channel')
      expect(app.get('[data-message-id="from-twigchat"] p img').attributes('src')).toBe('/personal')
      expect(draftField(app).text).toBe('Alias')
    } finally {
      app.unmount()
    }
  },
)

test.each(['receipt', 'echo'])(
  'a send first shown by its %s stays in the original chat and marks it unread once',
  async (first) => {
    const { app, open, feed, selections, receipts, sends } = openDesktop()
    const unread = () => app.get('nav [aria-label="Open pond chat"]').attributes('aria-description')

    try {
      await flushPromises()
      await open('pond')
      await draftField(app).fill('hello')

      await app.get('[aria-label="Send message"]').trigger('click')
      await app.get('[aria-label="Send message"]').trigger('click')
      await draftField(app).fill('an edit')
      await draftField(app).fill('hello')
      await open('fern')
      await draftField(app).fill('fern draft')

      const confirm = () => receipts[0](receipt('sent', 'hello'))
      const echo = () => feed('pond')(message('sent', 'hello', viewer.id))

      if (first === 'receipt') confirm()
      else echo()
      await flushPromises()
      expect(unread()).toBe('Unread messages.')
      expect(app.findAll('[data-message-id]')).toHaveLength(0)
      expect(draftField(app).text).toBe('fern draft')

      await open('pond')
      expect(app.get('[data-message-id="sent"] p').text()).toBe('hello')
      expect(unread()).toBeUndefined()
      await open('fern')

      if (first === 'receipt') echo()
      else confirm()
      echo()
      await flushPromises()

      expect(unread()).toBeUndefined()
      await open('pond')
      expect(app.findAll('[data-message-id]')).toHaveLength(1)
      expect(draftField(app).text).toBe('hello')
      const selection = selections.get(pond.login)
      expect(invokeCommand).toHaveBeenCalledWith(
        'open_channel',
        expect.objectContaining({
          selection,
          broadcasterId: pond.id,
          membershipId: pond.membershipId,
          viewerId: viewer.id,
        }),
      )
      expect(sends()).toEqual([['send_chat_message', { selection, text: 'hello' }]])

      await app.get('[aria-label="Send message"]').trigger('click')
      receipts[1](receipt('second', 'hello'))
      feed('pond')(message('second', 'hello', viewer.id))
      await settleChat()
      expect(app.findAll('[data-message-id] p').map((row) => row.text())).toEqual([
        'hello',
        'hello',
      ])
      expect(draftField(app).text).toBe('')
      expect(sends()).toHaveLength(2)
    } finally {
      app.unmount()
    }
  },
)

test('Twitch rejecting a long draft leaves the complete text available for editing', async () => {
  const { app, open, receipts, sends } = openDesktop()
  const text = '🐸'.repeat(501)
  try {
    await flushPromises()
    await open('pond')
    await draftField(app).fill(text)
    await app.get('[aria-label="Send message"]').trigger('click')
    expect(sends()).toHaveLength(1)
    expect(sends()[0][1]).toMatchObject({ text })
    receipts[0]({ kind: 'rejected', reason: 'Too long for Twitch' })
    await flushPromises()
    expect(draftField(app).text).toBe(text)
    expect(app.get('.toast').text()).toContain('Too long for Twitch')
  } finally {
    app.unmount()
  }
})

test.each([
  { kind: 'rejected', reason: 'Only followers may send here.' },
  { kind: 'held', reason: 'Your message is being reviewed.' },
  { kind: 'unknown' },
] as const)(
  'a $kind send keeps the draft in its own channel across a reconnect',
  async (outcome) => {
    const { app, open, feed, selections, receipts, sends } = openDesktop()
    const notice = () =>
      app
        .findAll('.toast')
        .map((toast) => toast.text())
        .join('')

    try {
      await flushPromises()
      await open('pond')
      await draftField(app).fill('good evening')
      await app.get('[aria-label="Send message"]').trigger('click')
      await open('fern')
      await draftField(app).fill('fern draft')
      receipts[0](outcome)
      await flushPromises()

      expect(draftField(app).text).toBe('fern draft')
      if ('reason' in outcome) expect(notice()).not.toContain(outcome.reason)

      feed('pond')({ kind: 'joined' })
      await open('pond')
      expect(draftField(app).text).toBe('good evening')
      if ('reason' in outcome) expect(notice()).toContain(outcome.reason)
      expect(app.findAll('[data-message-id]')).toHaveLength(0)
      expect(sends()).toEqual([
        ['send_chat_message', { selection: selections.get('pond'), text: 'good evening' }],
      ])
    } finally {
      app.unmount()
    }
  },
)

test.each(['Leave and rejoin', 'sign out and sign back in', 'retry the reader'])(
  'after %s, retired events and send completion leave a newer pending send untouched',
  async (replace) => {
    const { app, open, feed, selections, receipts, sends, changeAccount } = openDesktop()
    const sendButton = () => app.get('[aria-label="Send message"]')

    try {
      await flushPromises()
      await open('pond')
      const retired = feed('pond')
      const retiredSelection = selections.get('pond')
      await draftField(app).fill('old send')
      await sendButton().trigger('click')

      if (replace === 'Leave and rejoin') {
        await app.get('nav [aria-label="Open pond chat"]').trigger('contextmenu')
        await app.get('[role="menu"] .leave-channel').trigger('click')
        await flushPromises()
        await app.get('button[aria-label="Search chats"]').trigger('click')
        await app.get('[aria-label="Search chats"][role="dialog"] input').setValue(pond.login)
        await app.get('[aria-label="Search chats"][role="dialog"] form').trigger('submit')
      } else if (replace === 'sign out and sign back in') {
        changeAccount({ kind: 'signed-out' })
        await flushPromises()
        changeAccount({ kind: 'signed-in', viewer })
        await flushPromises()
        await open('pond')
      } else {
        retired({ kind: 'unavailable' })
        await flushPromises()
        await open('pond')
      }
      await flushPromises()

      const replacement = feed('pond')
      const selection = selections.get('pond')
      expect(selection).not.toBe(retiredSelection)
      replacement(message('visible', 'already delivered'))
      await draftField(app).fill('new send')
      expect(sendButton().attributes('disabled')).toBeUndefined()
      await sendButton().trigger('click')
      expect(draftField(app).text).toBe('')
      await draftField(app).fill('new draft')

      receipts[0](receipt('old', 'old send'))
      retired({ kind: 'delete', id: 'visible', eventId: 'old-deletion' })
      retired({ kind: 'banned' })
      await flushPromises()

      expect(draftField(app).text).toBe('new draft')
      expect(sendButton().attributes('disabled')).toBeDefined()
      expect(app.get('[data-message-id="visible"]').attributes('aria-description')).toBeUndefined()
      expect(app.find('[data-message-id="old"]').exists()).toBe(false)
      expect(app.find('main [role="status"]').exists()).toBe(false)

      await sendButton().trigger('click')
      replacement(message('old', 'old send', viewer.id))
      receipts[1](receipt('new', 'new send'))
      await settleChat()
      expect(app.findAll('[data-message-id] p').map((row) => row.text())).toEqual([
        'already delivered',
        'old send',
        'new send',
      ])
      expect(draftField(app).text).toBe('new draft')
      expect(sends()).toEqual([
        ['send_chat_message', { selection: retiredSelection, text: 'old send' }],
        ['send_chat_message', { selection, text: 'new send' }],
      ])
    } finally {
      app.unmount()
    }
  },
)
