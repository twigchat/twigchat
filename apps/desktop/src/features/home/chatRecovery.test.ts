import { settleChat } from '../chat/settleChat.fixture'
import { draftField } from '../chat/draftField.fixture'
import { flushPromises } from '@vue/test-utils'
import { expect, test } from 'vitest'
import { invokeCommand, message, openDesktop, pond, viewer } from './joinedChats.fixture'

test('a room denied during recovery explains why in the toast while its neighbor keeps reading', async () => {
  const { app, feed, open, sends } = openDesktop()

  try {
    await flushPromises()
    await open('pond')
    const pond = feed('pond')
    const fern = feed('fern')
    const first = message('first', 'before the disconnect')
    pond(first)
    await draftField(app).fill('draft in pond')
    pond({ kind: 'inaccessible' })
    pond({ kind: 'joined' })
    pond(message('late', 'after denial'))
    await flushPromises()

    const notice = app.get('.toast')

    expect(notice.text()).toContain("This channel's chat is inaccessible.")
    expect(notice.text()).not.toMatch(/banned/i)
    expect(draftField(app).text).toBe('draft in pond')
    expect(app.get('[aria-label="Send message"]').attributes('disabled')).toBeDefined()
    expect(app.findAll('[data-message-id] p').map((row) => row.text())).toEqual([
      'before the disconnect',
    ])
    await open('fern')
    fern(first)
    fern({ kind: 'joined' })
    fern(first)
    fern(message('next', 'back online'))
    await flushPromises()
    expect(app.findAll('[data-message-id] p').map((row) => row.text())).toEqual([
      'before the disconnect',
      'back online',
    ])
    await draftField(app).fill('fern can send')
    expect(app.get('[aria-label="Send message"]').attributes('disabled')).toBeUndefined()
    expect(sends()).toHaveLength(0)
    expect(invokeCommand.mock.calls.some(([name]) => name === 'open_guest_channel')).toBe(false)
  } finally {
    app.unmount()
  }
})

test('a kept room that fails verification can retry on reselection', async () => {
  const { app, open, feed, selections } = openDesktop({
    channels: [{ ...pond, keepConnection: true }],
  })
  try {
    await flushPromises()
    await open('pond')
    const previous = selections.get('pond')
    await draftField(app).fill('saved draft')
    feed('pond')({ kind: 'unverified' })
    await app.get('nav [aria-label="Open Home"]').trigger('click')
    await open('pond')
    await flushPromises()
    expect(selections.get('pond')).not.toBe(previous)
    expect(draftField(app).text).toBe('saved draft')
    feed('pond')(message('recovered', 'Reading again'))
    await settleChat()
    expect(app.get('[data-message-id="recovered"]').text()).toContain('Reading again')
  } finally {
    app.unmount()
  }
})

test('a verified replacement reconciles a sending retry whose event reached a closed reader', async () => {
  const { app, open, feed, deferJoins, sends } = openDesktop({
    channels: [{ ...pond, keepConnection: false }],
  })
  try {
    await flushPromises()
    await open('pond')
    await draftField(app).fill('protected draft')
    const original = feed('pond')
    original({ kind: 'read-only', reason: 'banned' })
    await flushPromises()
    await app
      .findAll('button')
      .find((button) => button.text() === 'Retry sending')!
      .trigger('click')
    deferJoins()
    await app.get('nav [aria-label="Open Home"]').trigger('click')
    original({ kind: 'sending-ready' })
    await open('pond')
    expect(draftField(app).readOnly).toBe(true)
    feed('pond')({ kind: 'joined' })
    await flushPromises()
    expect(draftField(app).readOnly).toBe(false)
    expect(app.find('.toast').exists()).toBe(false)
    expect(draftField(app).text).toBe('protected draft')
    expect(sends()).toHaveLength(0)
  } finally {
    app.unmount()
  }
})

test('revoking the viewer grant retires both readers and preserves both conversations through sign-in', async () => {
  const { app, feed, open, changeAccount, receipts, sends } = openDesktop()

  try {
    await flushPromises()
    const pond = feed('pond')
    const fern = feed('fern')
    await open('pond')
    pond(message('pond-1', 'pond history'))
    await draftField(app).fill('pond draft')
    await app.get('[aria-label="Send message"]').trigger('click')
    await open('fern')
    fern(message('fern-1', 'fern history'))
    await draftField(app).fill('fern draft')

    changeAccount({ kind: 'reauthorization-required' })
    receipts[0]({
      kind: 'accepted',
      id: 'old-send',
      senderId: viewer.id,
      senderName: viewer.login,
      text: 'pond draft',
    })
    pond({ kind: 'delete', id: 'pond-1', eventId: 'old-delete' })
    fern(message('old-reader', 'retired traffic'))
    await flushPromises()

    expect(app.get('main').attributes('aria-label')).toBe('#fern')
    expect(app.get('main [role="status"]').text()).toContain('Live chat paused')
    expect(app.findAll('[data-message-id] p').map((row) => row.text())).toEqual(['fern history'])
    expect(draftField(app).text).toBe('fern draft')
    expect(app.get('[aria-label="Send message"]').attributes('disabled')).toBeDefined()
    await open('pond')
    expect(draftField(app).text).toBe('pond draft')
    expect(app.findAll('[data-message-id] p').map((row) => row.text())).toEqual(['pond history'])
    expect(app.get('[data-message-id="pond-1"]').attributes('aria-description')).toBeUndefined()
    expect(invokeCommand.mock.calls.filter(([name]) => name === 'close_channel')).toHaveLength(2)
    expect(invokeCommand.mock.calls.some(([name]) => name === 'open_guest_channel')).toBe(false)

    changeAccount({ kind: 'signed-in', viewer })
    await flushPromises()
    await open('fern')
    feed('fern')(message('new-reader', 'new grant'))
    await settleChat()
    expect(draftField(app).text).toBe('fern draft')
    expect(app.findAll('[data-message-id] p').map((row) => row.text())).toEqual([
      'fern history',
      'new grant',
    ])
    expect(app.get('[aria-label="Send message"]').attributes('disabled')).toBeUndefined()
    expect(sends()).toHaveLength(1)
  } finally {
    app.unmount()
  }
})

test.each(['inaccessible', 'banned'] as const)(
  'an exact lookup that resolves to the %s membership keeps its original access decision',
  async (kind) => {
    const { app, feed, open } = openDesktop()

    try {
      await flushPromises()
      await open('pond')
      const original = feed('pond')
      original(message('saved', 'before the restriction'))
      await draftField(app).fill('saved draft')
      original({ kind })
      await app.get('nav [aria-label="Open Home"]').trigger('click')
      await app.get('button[aria-label="Search chats"]').trigger('click')
      await app.get('[aria-label="Search chats"][role="dialog"] input').setValue('pond')
      await app.get('[aria-label="Search chats"][role="dialog"] form').trigger('submit')
      await flushPromises()
      feed('pond')(message('duplicate-reader', 'should not attach'))
      await flushPromises()

      expect(app.get('[aria-label="Send message"]').attributes('disabled')).toBeDefined()
      expect(app.get('[data-message-id="saved"]').text()).toContain('before the restriction')
      expect(app.find('[data-message-id="duplicate-reader"]').exists()).toBe(false)
      expect(draftField(app).text).toBe('saved draft')
      expect(app.get('.toast').text()).toContain(kind)
      expect(invokeCommand.mock.calls.some(([name]) => name === 'open_guest_channel')).toBe(false)
    } finally {
      app.unmount()
    }
  },
)
