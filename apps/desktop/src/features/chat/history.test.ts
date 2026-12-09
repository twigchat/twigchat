import { expect, test, vi } from 'vitest'
import { createHistory, historyLimit, type EmoteSnapshot } from './history'

const original = {
  id: 'original',
  senderId: 'author',
  senderName: 'Author',
  timestamp: '2026-11-28T18:00:00Z',
  text: 'the original text',
}
const deletion = { kind: 'delete', id: original.id, eventId: 'delete-original' } as const

test('send colors follow the latest sender identity across eviction and late history', () => {
  const history = createHistory()
  history.deliver({ ...original, senderColor: '#123456' })
  history.deliver({
    ...original,
    id: 'new-color',
    timestamp: '2026-11-28T18:01:00Z',
    senderColor: '#abcdef',
  })
  for (let i = 0; i < historyLimit; i++)
    history.deliver({ ...original, id: 'other-' + i, senderId: 'other', senderColor: '#ffffff' })
  expect(history.messageById('new-color')).toBeUndefined()
  history.deliver({ ...original, id: 'backfill', historical: true, senderColor: '#123456' })
  history.confirm({ ...original, id: 'sent' })
  expect(history.messageById('sent')?.senderColor).toBe('#abcdef')

  history.deliver({ ...original, id: 'echo', timestamp: '2026-11-28T18:02:00Z' })
  history.confirm({ ...original, id: 'default-color' })
  expect(history.messageById('default-color')?.senderColor).toBeUndefined()
})

test('receipt colors stay scoped to the sender and conversation and respect supplied colors', () => {
  const history = createHistory()
  history.deliver({ ...original, senderColor: '#123456' })
  history.confirm({ ...original, id: 'other-viewer', senderId: 'other' })
  expect(history.messageById('other-viewer')?.senderColor).toBeUndefined()
  history.confirm({ ...original, id: 'supplied-color', senderColor: '#abcdef' })
  expect(history.messageById('supplied-color')?.senderColor).toBe('#abcdef')

  const other = createHistory()
  other.confirm(original)
  expect(other.messageById(original.id)?.senderColor).toBeUndefined()
})

test.each(['before receipt', 'before echo', 'after echo'])(
  'first-message metadata %s survives send confirmation without creating activity',
  (order) => {
    const arrived = vi.fn()
    const history = createHistory(arrived)
    const mark = () => history.highlight(original.id, 'first-message')
    if (order === 'before receipt') mark()
    expect(history.messages.value).toEqual([])
    history.confirm({ ...original, own: true })
    if (order === 'before echo') mark()
    history.deliver({ ...original, senderColor: '#123456', badges: ['vip/1'] })
    if (order === 'after echo') mark()
    mark()

    expect(history.messages.value).toEqual([
      {
        ...original,
        own: true,
        senderColor: '#123456',
        badges: ['vip/1'],
        highlight: 'first-message',
        deleted: undefined,
      },
    ])
    expect(arrived).toHaveBeenCalledTimes(1)
  },
)

test.each(['before', 'after'])(
  'first-message metadata %s a Channel Points message preserves reward precedence',
  (order) => {
    const history = createHistory()
    if (order === 'before') history.highlight(original.id, 'first-message')
    history.deliver({ ...original, highlight: 'channel-points' })
    if (order === 'after') history.highlight(original.id, 'first-message')
    expect(history.messages.value[0].highlight).toBe('channel-points')
  },
)

test('late first-message metadata respects deletions and room clears', () => {
  const history = createHistory()
  history.deliver(original)
  history.moderate(deletion)
  history.highlight(original.id, 'first-message')
  expect(history.messages.value).toEqual([{ ...original, deleted: true }])

  history.moderate({ kind: 'clear', eventId: 'clear', timestamp: '2026-11-28T18:00:01Z' })
  history.highlight(original.id, 'first-message')
  history.deliver(original)
  expect(history.messages.value).toEqual([])
})

test('pending first-message metadata is bounded and scoped to the matching message ID', () => {
  const history = createHistory()
  history.highlight('expired', 'first-message')
  for (let i = 0; i < 4096; i++) history.highlight('pending-' + i, 'first-message')
  history.deliver({ ...original, id: 'expired' })
  history.deliver({ ...original, id: 'pending-4095' })
  history.deliver({ ...original, id: 'ordinary' })
  expect(history.messages.value.map((line) => line.highlight)).toEqual([
    undefined,
    'first-message',
    undefined,
  ])
})

test('an open thread keeps its family across timeline eviction and respects moderation', () => {
  const history = createHistory()
  const replyTo = (id: string, parent: string, threadId?: string) => ({
    ...original,
    id,
    replyParent: { id: parent, text: 'parent text', senderName: 'Author', threadId },
  })
  history.deliver(original)
  history.deliver(replyTo('first', original.id))
  history.selectThread(original.id)
  history.deliver(replyTo('nested', 'first'))
  history.deliver(replyTo('sibling', original.id))
  for (let i = 0; i < historyLimit; i++) history.deliver({ ...original, id: 'outside-' + i })
  history.deliver(replyTo('late', 'unknown-direct-parent', original.id))
  const ids = () => history.threadMessages.value.map((line) => line.id)
  expect(ids()).toEqual([original.id, 'first', 'nested', 'sibling', 'late'])
  for (let i = 0; i <= 2 * historyLimit; i++) history.deliver(replyTo('reply-' + i, original.id))
  expect(ids()).toHaveLength(6 + 2 * historyLimit)
  expect(history.messages.value.some((line) => line.id === 'first')).toBe(false)
  history.moderate(deletion)
  expect(history.threadMessages.value[0].deleted).toBe(true)
  history.selectThread()
  expect(ids()).toEqual([])
  expect(history.messageById('first')).toBeUndefined()
  expect(history.messageById('reply-' + 2 * historyLimit)).toBeDefined()
})

test('a retained deletion survives duplicate deliveries and counts toward normal eviction', () => {
  const history = createHistory()
  const next = { ...original, id: 'next' }

  history.deliver(original)
  history.deliver(next)
  history.moderate(deletion)
  history.moderate(deletion)

  // The visible row keeps its own state even after the bounded replay cache turns over.
  for (let i = 0; i < 5000; i++) {
    history.moderate({ kind: 'delete', id: 'unseen-' + i, eventId: 'delete-' + i })
  }

  history.deliver({ ...original, text: 'late echo' })
  history.confirm({ ...original, text: 'late send receipt' })

  expect(history.messages.value).toEqual([{ ...original, deleted: true }, next])

  for (let i = 0; i < historyLimit - 1; i++) {
    history.deliver({ ...original, id: 'new-' + i })
  }

  history.deliver(original)

  expect(history.messages.value).toHaveLength(historyLimit)
  expect(history.messages.value[0]).toEqual(next)
  expect(history.messages.value.some((line) => line.id === original.id)).toBe(false)
})

test('a delete before delivery cannot create a row from an echo or a send receipt', () => {
  const history = createHistory()

  history.beginSend()
  history.moderate(deletion)
  history.deliver(original)
  history.confirm(original)
  history.endSend()

  expect(history.messages.value).toEqual([])
})

test('a deleted provisional row cannot return after a clear and a late authoritative echo', () => {
  const history = createHistory()

  history.beginSend()
  history.confirm(original)
  history.endSend()
  history.moderate(deletion)

  expect(history.messages.value).toEqual([{ ...original, deleted: true }])

  history.moderate({ kind: 'clear', eventId: 'clear', timestamp: '2026-11-28T18:00:01Z' })
  history.deliver({ ...original, timestamp: '2026-11-28T18:00:02Z' })

  expect(history.messages.value).toEqual([])
})

test.each(['echo', 'receipt'])(
  '%s first keeps the same artwork through enrichment, deletion and replay',
  (first) => {
    const arrived = vi.fn()
    const history = createHistory(arrived)
    const find = (id: string) => (name: string) =>
      name === 'Alias' ? { id, src: '/' + id, width: 32, height: 32 } : undefined
    const initial = { find: find('first') }
    const changed = { find: find('new') }
    const receipt = { ...original, text: 'Kappa  Alias' }
    const twitch = { kind: 'emote' as const, text: 'Kappa', src: '/twitch' }
    const echo = { ...receipt, fragments: [twitch, { kind: 'text' as const, text: '  Alias' }] }

    history.beginSend()
    if (first === 'echo') history.deliver(echo, initial)
    else history.confirm(receipt, initial)
    history.moderate(deletion)
    history.deliver(echo, changed)
    history.confirm(receipt, changed)
    history.endSend()
    history.deliver({ ...echo, text: 'changed duplicate' }, changed)

    expect(arrived).toHaveBeenCalledTimes(1)
    expect(history.messages.value).toEqual([
      {
        ...echo,
        deleted: true,
        fragments: [
          twitch,
          { kind: 'text', text: '  ' },
          { kind: 'emote', source: 'catalogue', text: 'Alias', ...initial.find('Alias') },
        ],
      },
    ])
  },
)

test('cleared and evicted rows stay gone when the initial emotes arrive', () => {
  const history = createHistory()
  const pending: EmoteSnapshot = {}
  const line = { ...original, text: 'Alias', fragments: [{ kind: 'text' as const, text: 'Alias' }] }

  history.deliver(line, pending)
  history.moderate({ kind: 'clear', eventId: 'clear', timestamp: original.timestamp })
  for (let i = 0; i <= historyLimit; i++) {
    history.deliver({ ...line, id: 'row-' + i, timestamp: '2026-11-28T18:01:00Z' }, pending)
  }
  history.resolveInitialSnapshot(pending, () => ({
    id: 'filled',
    src: '/filled',
    width: 32,
    height: 32,
  }))
  expect(history.messages.value).toHaveLength(historyLimit)
  expect(history.messages.value[0].id).toBe('row-1')
  expect(history.messages.value.every((row) => row.fragments?.[0].kind === 'emote')).toBe(true)
})

test.each(['receipt', 'echo'])('personal emotes survive a send with the %s first', (first) => {
  const history = createHistory()
  const art = { id: 'personal', src: '/personal', width: 32, height: 32 }
  const publicSet = { find: () => ({ ...art, src: '/channel' }) }
  const receipt = { ...original, text: 'Alias Alias' }
  const twitch = { kind: 'emote' as const, text: 'Alias', src: '/twitch' }
  const echo = { ...receipt, fragments: [twitch, { kind: 'text' as const, text: ' Alias' }] }

  const personal = { viewerId: original.senderId, emotes: new Map([['Alias', art]]) }
  history.beginSend()
  history.deliver({ ...echo, id: 'same-viewer-on-another-client' }, publicSet)

  if (first === 'receipt') {
    history.rememberSentArtwork(receipt.id, personal)
    history.confirm(receipt, publicSet)
    expect(history.messages.value[1].fragments?.[0]).toMatchObject({ src: '/personal' })
    history.endSend()
    history.beginSend()
  }

  history.deliver(echo, publicSet)
  if (first === 'echo') history.rememberSentArtwork(receipt.id, personal)
  history.confirm(receipt, publicSet)
  history.endSend()
  history.deliver(echo, publicSet)

  expect(history.messages.value).toHaveLength(2)
  expect(history.messages.value[0].fragments?.at(-1)).toMatchObject({ src: '/channel' })
  expect(history.messages.value[1]).toMatchObject({
    text: 'Alias Alias',
    fragments: [twitch, { kind: 'text', text: ' ' }, { kind: 'emote', src: '/personal' }],
  })
})

test('a late clear keeps sent artwork for an authoritative echo newer than its cutoff', () => {
  const history = createHistory()
  const art = { id: 'personal', src: '/personal', width: 32, height: 32 }
  const line = { ...original, text: 'Alias' }
  history.beginSend()
  history.rememberSentArtwork(line.id, {
    viewerId: line.senderId,
    emotes: new Map([['Alias', art]]),
  })
  history.confirm(line)
  history.endSend()
  history.moderate({ kind: 'clear', eventId: 'delayed', timestamp: '2026-11-28T17:59:59Z' })
  expect(history.messages.value).toHaveLength(0)
  history.deliver({ ...line, fragments: [{ kind: 'text', text: line.text }] })
  expect(history.messages.value[0].fragments?.[0]).toMatchObject({ src: '/personal' })
})
