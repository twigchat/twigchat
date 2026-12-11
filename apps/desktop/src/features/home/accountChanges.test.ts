import { settleChat } from '../chat/settleChat.fixture'
import { draftField } from '../chat/draftField.fixture'
import { flushPromises } from '@vue/test-utils'
import { expect, test } from 'vitest'
import { invokeCommand, message, openDesktop, pond, viewer } from './joinedChats.fixture'

test.each([false, true])(
  'account replacement discards a locked private command (resting = %s)',
  async (resting) => {
    for (const signOut of [false, true]) {
      const { app, open, feed, changeAccount } = openDesktop({
        channels: [{ ...pond, keepConnection: !resting }],
      })
      try {
        await flushPromises()
        await open('pond')
        await draftField(app).fill('/w pebble fictional private draft')
        feed('pond')({ kind: 'read-only', reason: 'banned' })
        if (resting) await app.get('nav [aria-label="Open Home"]').trigger('click')
        changeAccount(
          signOut
            ? { kind: 'signed-out', generation: 1 }
            : { kind: 'signed-in', viewer: { id: '27', login: 'reed' }, generation: 1 },
        )
        await flushPromises()
        await open('pond')
        expect(draftField(app).text).toBe('')
        expect(app.text()).not.toContain('fictional private draft')
      } finally {
        app.unmount()
      }
    }
  },
)

test('a new signed-out session replaces public readers even when the account update skips a sign-in', async () => {
  const { app, open, feed, selections, changeAccount } = openDesktop()

  try {
    await flushPromises()
    changeAccount({ kind: 'signed-out', generation: 1 })
    await open('pond')
    await draftField(app).fill('guest draft')
    const original = feed('pond')
    const oldSelection = selections.get('pond')
    original(message('original', 'old history'))
    changeAccount({ kind: 'signed-out', generation: 2 })
    await flushPromises()

    expect(selections.get('pond')).not.toBe(oldSelection)
    original({ kind: 'delete', eventId: 'retired', id: 'original' })
    feed('pond')(message('new', 'live again'))
    await settleChat()
    expect(app.get('[data-message-id="original"]').attributes('aria-description')).toBeUndefined()
    expect(app.findAll('[data-message-id] p').map((row) => row.text())).toEqual([
      'old history',
      'live again',
    ])
    expect(draftField(app).text).toBe('guest draft')
    expect(app.get('[aria-label="Send message"]').attributes('disabled')).toBeDefined()
  } finally {
    app.unmount()
  }
})

test("switching viewers retains both drafts and checks the new viewer's access in each room", async () => {
  const { app, open, feed, selections, sends, changeAccount, deferJoins } = openDesktop()
  const send = () => app.get('[aria-label="Send message"]')
  const nextViewer = { id: '27', login: 'reed' }

  try {
    await flushPromises()
    await open('pond')
    await draftField(app).fill('draft in pond')
    feed('pond')(message('pond-history', 'before the switch'))
    await open('fern')
    await draftField(app).fill('draft in fern')
    deferJoins()
    changeAccount({ kind: 'signed-in', viewer: nextViewer, generation: 1 })
    await flushPromises()

    expect(app.get('main').attributes('aria-label')).toBe('#fern')
    expect(draftField(app).text).toBe('draft in fern')
    expect(send().attributes('disabled')).toBeDefined()
    feed('fern')({ kind: 'inaccessible' })
    await flushPromises()
    expect(app.get('.toast').text()).toContain('inaccessible')
    expect(send().attributes('disabled')).toBeDefined()
    expect(sends()).toHaveLength(0)

    await open('pond')
    expect(draftField(app).text).toBe('draft in pond')
    expect(app.get('[data-message-id="pond-history"]').text()).toContain('before the switch')
    expect(send().attributes('disabled')).toBeDefined()
    feed('pond')({ kind: 'joined' })
    await flushPromises()
    expect(send().attributes('disabled')).toBeUndefined()
    await send().trigger('click')
    expect(invokeCommand).toHaveBeenCalledWith(
      'open_channel',
      expect.objectContaining({
        selection: selections.get('pond'),
        broadcasterId: '51',
        viewerId: nextViewer.id,
      }),
    )
    expect(sends()).toEqual([
      ['send_chat_message', { selection: selections.get('pond'), text: 'draft in pond' }],
    ])
  } finally {
    app.unmount()
  }
})

test('a new sign-in by the same viewer retires the old send even if account updates arrive together', async () => {
  const { app, open, feed, selections, receipts, sends, changeAccount } = openDesktop()
  const send = () => app.get('[aria-label="Send message"]')

  try {
    await flushPromises()
    changeAccount({ kind: 'signed-in', viewer, generation: 3 })
    await open('pond')
    const oldSelection = selections.get('pond')
    const oldFeed = feed('pond')
    await draftField(app).fill('from the first session')
    await send().trigger('click')

    // Windows can report its latest account state before Vue observes the intermediate sign-out.
    changeAccount({ kind: 'signed-in', viewer, generation: 4 })
    await flushPromises()
    const currentSelection = selections.get('pond')

    expect(currentSelection).not.toBe(oldSelection)
    expect(draftField(app).text).toBe('from the first session')
    await draftField(app).fill('from the next session')
    await send().trigger('click')
    oldFeed({ kind: 'banned' })
    receipts[0]({ kind: 'banned', reason: 'old restriction' })
    changeAccount({ kind: 'retrying', viewer, generation: 4 })
    changeAccount({ kind: 'signed-in', viewer, generation: 4 })
    await flushPromises()

    expect(selections.get('pond')).toBe(currentSelection)
    expect(send().attributes('disabled')).toBeDefined()
    expect(draftField(app).text).toBe('')
    feed('pond')(message('late-echo', 'from the first session', viewer.id))
    receipts[1]({
      kind: 'accepted',
      id: 'new',
      senderId: viewer.id,
      senderName: viewer.login,
      text: 'from the next session',
    })
    await settleChat()

    expect(app.findAll('[data-message-id] p').map((row) => row.text())).toEqual([
      'from the first session',
      'from the next session',
    ])
    expect(draftField(app).text).toBe('')
    expect(sends()).toEqual([
      ['send_chat_message', { selection: oldSelection, text: 'from the first session' }],
      ['send_chat_message', { selection: currentSelection, text: 'from the next session' }],
    ])
    expect(invokeCommand).toHaveBeenCalledWith(
      'open_channel',
      expect.objectContaining({
        selection: currentSelection,
        viewerId: viewer.id,
        generation: 4,
      }),
    )
  } finally {
    app.unmount()
  }
})
