import { expect, test, vi } from 'vitest'
import { createHistory, historyLimit } from './history'
import { nearlyIdentical } from './localSlowMode'

test('95% similarity includes the boundary and counts edits in Unicode code points', () => {
  const text = 'abcdefghijklmnopqrst'

  for (const [left, right, expected] of [
    ['Kappa', 'Kappa', true],
    ['Kappa', 'kappa', false],
    [text, 'aBcdefghijklmnopqrst', true],
    [text, 'aBCdefghijklmnopqrst', false],
    [text, 'bcdefghijklmnopqrst', true],
    [text, 'abdefghijklmnopqrs', false],
    [text.repeat(2), text.slice(1) + text + '!', true],
    ['🐸'.repeat(18) + 'x', '🐸'.repeat(18) + 'y', false],
    ['🐸'.repeat(19) + 'x', '🐸'.repeat(19) + 'y', true],
    ['🐸'.repeat(500), '🍄'.repeat(500), false],
  ] as const) {
    expect(nearlyIdentical(left, right)).toBe(expected)
    expect(nearlyIdentical(right, left)).toBe(expected)
  }
})

function message(id: string, text: string, senderId = 'fern') {
  return { id, senderId, senderName: senderId, text, timestamp: '2026-11-29T12:00:00Z' }
}

test.each([
  ['zero-width space', 'hello', 'hello\u200b'],
  ['legacy invisible suffix', 'hello', 'hello \u{e0000}'],
  ['combining grapheme joiner suffix', 'hello', 'hello \u034f'],
  ['repeated separator', 'hello chat', 'hello  chat'],
])('slow mode hides a short repeat with a %s', (_, original, repeat) => {
  const history = createHistory()
  history.localSlowMode.value = true
  history.deliver(message('first', original))
  history.deliver(message('repeat', repeat))

  expect(history.messages.value.map(({ id }) => id)).toEqual(['first'])
  history.localSlowMode.value = false
  expect(history.messages.value.at(-1)?.text).toBe(repeat)
})

test('slow mode keeps visibly different text and compares only the previous message from that sender', () => {
  const history = createHistory()
  history.localSlowMode.value = true
  history.deliver(message('first', 'hello chat'))
  history.deliver(message('other-sender', 'hello  chat', 'reed'))
  history.deliver(message('changed', 'hellochat'))
  history.deliver(message('new', 'hello chat'))

  expect(history.messages.value.map(({ id }) => id)).toEqual([
    'first',
    'other-sender',
    'changed',
    'new',
  ])
  expect(nearlyIdentical('👩‍💻', '👩💻')).toBe(false)
})

test('compare against the last arrival from each sender, even when it was hidden', () => {
  const arrived = vi.fn()
  const history = createHistory(arrived)
  const visible = () => history.messages.value.map(({ id }) => id)
  history.localSlowMode.value = true

  history.deliver(message('first', '12345678901234567890'))
  history.deliver(message('neighbor', '12345678901234567890', 'reed'))
  history.deliver(message('one-edit', '1234567890123456789!'))
  history.deliver(message('two-edits', '123456789012345678!!'))
  history.moderate({ kind: 'delete', id: 'one-edit', eventId: 'deleted' })
  expect(visible()).toEqual(['first', 'neighbor'])
  expect(arrived).toHaveBeenCalledTimes(2)

  history.localSlowMode.value = false
  expect(visible()).toEqual(['first', 'neighbor', 'one-edit', 'two-edits'])
  expect(history.messages.value[2].deleted).toBe(true)
  expect(arrived).toHaveBeenCalledTimes(2)
})

test('replacing a provisional send updates its comparison and the following message', () => {
  const history = createHistory()
  history.localSlowMode.value = true
  history.deliver(message('first', 'hello'))
  history.confirm(message('receipt', 'hello'))
  history.deliver(message('following', 'wave'))
  expect(history.messages.value.map(({ id }) => id)).toEqual(['first', 'following'])

  history.deliver(message('receipt', 'wave'))
  expect(history.messages.value.map(({ id }) => id)).toEqual(['first', 'receipt'])
})

test.each(['receipt', 'echo'])('own repeats stay visible when the %s arrives first', (first) => {
  const history = createHistory()
  history.localSlowMode.value = true
  history.deliver(message('other', 'same', 'reed'))
  history.deliver(message('other-repeat', 'same', 'reed'))
  history.deliver({ ...message('own-first', 'same'), own: true })
  const repeat = message('own-repeat', 'same')
  const receipt = () => history.confirm({ ...repeat, own: true })
  const echo = () => history.deliver(repeat)

  if (first === 'receipt') {
    receipt()
    echo()
  } else {
    echo()
    receipt()
  }

  expect(history.messages.value.map(({ id }) => id)).toEqual(['other', 'own-first', 'own-repeat'])
})

test('a hidden row stays hidden after its predecessor expires and a cleared sender starts fresh', () => {
  const history = createHistory()
  history.deliver(message('first', 'hello'))
  history.deliver(message('second', 'hello'))

  for (let index = 0; index < historyLimit - 1; index++) {
    history.deliver(message(String(index), String(index), 'reed'))
  }

  history.localSlowMode.value = true
  expect(history.messages.value.some(({ id }) => id === 'second')).toBe(false)
  history.moderate({
    kind: 'clear-sender',
    senderId: 'fern',
    eventId: 'clear',
    timestamp: '2026-11-29T12:00:01Z',
  })
  history.deliver({ ...message('again', 'hello'), timestamp: '2026-11-29T12:00:02Z' })
  expect(history.messages.value.at(-1)?.id).toBe('again')
})
