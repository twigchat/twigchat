import { computed, shallowRef } from 'vue'
import { expect, test } from 'vitest'
import { createConversation } from './conversation'
import { emptyFilters, messageVisibility, type ChatFilters } from './messageVisibility'

const viewer = { id: '42', login: 'River_Fern' }
const message = { senderName: 'Bot', senderLogin: 'bot', text: '' }

test('terms match literal substrings, and sender filters use the exact Twitch login', () => {
  const visible = messageVisibility({ ...emptyFilters, terms: ['a+b'], users: ['creek'] })
  expect(visible({ ...message, text: 'An A+Bcd' })).toBe(false)
  expect(visible({ ...message, text: 'aaab' })).toBe(true)
  expect(visible({ ...message, senderLogin: 'CREEK' })).toBe(false)
  expect(visible({ ...message, senderName: 'Creek', senderLogin: 'creekside' })).toBe(true)
  expect(visible({ ...message, senderName: 'Creek', senderLogin: undefined })).toBe(false)
})

test('a mention of the current viewer survives every filter, including a Twitch-identified mention', () => {
  const filters = { ...emptyFilters, users: ['bot'], weebFilter: true }
  const visible = messageVisibility(filters, viewer)
  expect(visible({ ...message, text: 'AYAYA (@river_FERN)!' })).toBe(true)
  expect(visible({ ...message, text: 'river_fern, look' })).toBe(true)
  expect(visible({ ...message, text: 'hey @localized', mentionedUserIds: ['42'] })).toBe(true)
  expect(
    visible({ ...message, text: '@river_ferns or _river_fern?', mentionedUserIds: ['8'] }),
  ).toBe(false)
  expect(
    messageVisibility(filters)({ ...message, text: '@river_fern', mentionedUserIds: ['42'] }),
  ).toBe(false)
  expect(messageVisibility(emptyFilters)({ ...message, text: 'AYAYA' })).toBe(true)
  expect(visible({ ...message, senderLogin: 'another', text: 'ayaya' })).toBe(false)
})

test('filter changes reveal retained, moderated history without generating unread activity', () => {
  const filters = shallowRef<ChatFilters>({ ...emptyFilters, terms: ['spoiler'] })
  const visible = computed(() => messageVisibility(filters.value))
  const room = createConversation('pond', undefined, undefined, (row) => visible.value(row))
  room.receive({ kind: 'joined' })
  room.receive({
    ...message,
    kind: 'message',
    id: 'm1',
    senderId: '8',
    text: 'spoiler',
    timestamp: '2026-01-01T12:00:00Z',
  })

  expect(room.messages).toHaveLength(0)
  expect(room.suggestMentions('b')).toEqual([])
  expect(room.unread).toBe(false)
  room.receive({ kind: 'delete', eventId: 'd1', id: 'm1' })
  filters.value = emptyFilters

  expect(room.messages).toMatchObject([{ id: 'm1', deleted: true }])
  expect(room.unread).toBe(false)
  filters.value = { ...emptyFilters, users: ['bot'] }
  room.receive({
    kind: 'clear-sender',
    eventId: 'c1',
    senderId: '8',
    timestamp: '2026-01-01T12:01:00Z',
  })
  filters.value = emptyFilters
  expect(room.messages).toMatchObject([{ id: 'm1', deleted: true }])
})
