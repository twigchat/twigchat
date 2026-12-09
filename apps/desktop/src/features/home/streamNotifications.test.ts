import { invoke } from '@tauri-apps/api/core'
import { beforeEach, expect, test, vi } from 'vitest'
import { StreamNotifications } from './streamNotifications'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn().mockResolvedValue(undefined) }))

beforeEach(() => {
  vi.mocked(invoke).mockClear()
})

test('a poll can notify only the membership that was joined for that request', () => {
  const notifications = new StreamNotifications()
  const room = { id: '9', membershipId: 'first', displayName: 'Fern', login: 'fern', avatarUrl: '' }
  const fromSearch = notifications.beginRead()
  notifications.track([room])
  fromSearch(room.id)
  notifications.beginRead()(room.id, { streamId: 'morning' })
  expect(invoke).not.toHaveBeenCalled()

  const beforeLeave = notifications.beginRead()
  notifications.track([])
  notifications.track([{ ...room, membershipId: 'again' }])
  beforeLeave(room.id)
  notifications.beginRead()(room.id, { streamId: 'midday' })
  expect(invoke).not.toHaveBeenCalled()

  const beforeRename = notifications.beginRead()
  notifications.track([{ ...room, membershipId: 'again', displayName: 'Lake' }])
  beforeRename(room.id, { streamId: 'evening' })
  expect(invoke).toHaveBeenCalledExactlyOnceWith('notify_go_live', {
    channelName: 'Lake',
    channelLogin: 'fern',
    streamTitle: '',
  })
})

test('category notifications follow the opt-in within a broadcast independently of go-live', () => {
  const notifications = new StreamNotifications()
  const room = {
    id: '9',
    membershipId: 'first',
    displayName: 'Fern',
    login: 'fern',
    avatarUrl: '',
    goLiveMuted: true,
  }
  const observe = (streamId: string, gameName?: string) =>
    notifications.beginRead()(room.id, { streamId, gameName })

  notifications.track([room])
  observe('morning', 'Art')
  observe('morning', 'Chess')
  notifications.track([{ ...room, categoryChangeNotifications: true }])
  observe('morning', ' Chess ')
  observe('morning', '')
  notifications.beginRead()(room.id)
  observe('morning', 'Chess')
  expect(invoke).not.toHaveBeenCalled()

  observe('morning', 'Music')
  observe('morning', 'Music')
  observe('afternoon')
  observe('afternoon', 'Travel')
  notifications.track([room])
  observe('afternoon', 'Art')
  expect(invoke).toHaveBeenCalledExactlyOnceWith('notify_category_change', {
    channelName: 'Fern',
    categoryName: 'Music',
  })
})
