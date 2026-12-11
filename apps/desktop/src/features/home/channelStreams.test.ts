import { draftField } from '../chat/draftField.fixture'
import { Channel, invoke } from '@tauri-apps/api/core'
import { flushPromises, mount } from '@vue/test-utils'
import { afterEach, expect, test, vi } from 'vitest'
import App from '../../App.vue'
import type { AccountStatus } from '../account/useTwitchAccount'
import type { TwitchChannelResult } from './useTwitchChannelSearch'
import type { JoinedChannel } from './useJoinedChannels'

vi.mock('@tauri-apps/api/core', () => ({
  isTauri: () => true,
  invoke: vi.fn(),
  Channel: class {
    constructor(readonly onmessage: (event: unknown) => void) {}
  },
}))

const pond = { id: '51', login: 'pond', displayName: 'Pond', avatarUrl: '', membershipId: 'a' }
const fern = { id: '72', login: 'fern', displayName: 'Fern', avatarUrl: '', membershipId: 'b' }
const lily = { id: '83', login: 'lily', displayName: 'Lily', avatarUrl: '' }
const ready = { kind: 'ready', streams: [{ id: '51', viewerCount: 0, title: 'By the pond' }] }

function desktop(
  read: () => unknown = () => ready,
  searchResults: TwitchChannelResult[] | (() => Promise<TwitchChannelResult[]>) = [
    { ...pond, isLive: true },
    { ...lily, isLive: false, gameName: 'Art' },
  ],
  saved: JoinedChannel[] = [pond, fern],
) {
  vi.useFakeTimers({ toFake: ['Date', 'setTimeout', 'clearTimeout'] })
  let observer!: Channel<AccountStatus>

  vi.mocked(invoke)
    .mockReset()
    .mockImplementation(async (command, args) => {
      if (
        command === 'observe_account' &&
        args &&
        'onChange' in args &&
        args.onChange instanceof Channel
      ) {
        observer = args.onChange
        observer.onmessage({ kind: 'signed-in', viewer: { id: '9', login: 'me' } })
      }
      if (command === 'list_joined_channels') return saved
      if (command === 'get_channel_streams') return read()
      if (command === 'search_twitch_channels') {
        return typeof searchResults === 'function' ? searchResults() : searchResults
      }
    })

  const app = mount(App)
  const batches = () =>
    vi
      .mocked(invoke)
      .mock.calls.filter(([command]) => command === 'get_channel_streams')
      .map(([, args]) => args)
  const account = (state: AccountStatus) => observer.onmessage(state)

  const deliver = (login: string, update: object) => {
    const args = vi
      .mocked(invoke)
      .mock.calls.find(
        ([command, args]) =>
          command === 'open_channel' && args && 'login' in args && args.login === login,
      )?.[1]
    if (!args || !('onUpdate' in args) || !(args.onUpdate instanceof Channel))
      throw Error('Missing reader')
    args.onUpdate.onmessage({ channel: login, update })
  }

  return { app, batches, account, deliver }
}

afterEach(() => vi.useRealTimers())

test('a sending ban preserves an independent offline stream watch', async () => {
  const { app, batches, deliver } = desktop(
    () => ({ kind: 'ready', streams: [] }),
    [],
    [{ ...pond, keepConnection: true }],
  )
  try {
    await flushPromises()
    await app.get('nav [aria-label="Open pond chat"]').trigger('click')
    deliver('pond', { kind: 'joined' })
    deliver('pond', { kind: 'stream-watch', active: true })
    await flushPromises()
    const before = batches().length
    deliver('pond', { kind: 'banned' })
    deliver('pond', { kind: 'read-only', reason: 'banned' })
    await vi.advanceTimersByTimeAsync(60_000)
    expect(batches()).toHaveLength(before)
  } finally {
    app.unmount()
  }
})

test('a saved channel can notify on Home after its offline chat disconnects', async () => {
  const streams: { id: string; streamId: string; title: string }[] = []
  const { app, deliver } = desktop(() => ({ kind: 'ready', streams }))
  try {
    await flushPromises()
    await app.get('nav [aria-label="Open pond chat"]').trigger('click')
    deliver('pond', { kind: 'stream-watch', active: true })
    await flushPromises()
    await app.get('nav [aria-label="Open Home"]').trigger('click')
    await flushPromises()
    streams.push({ id: pond.id, streamId: 'evening', title: 'Evening' })
    await vi.advanceTimersByTimeAsync(60_000)
    expect(invoke).toHaveBeenCalledWith('notify_go_live', {
      channelLogin: 'pond',
      channelName: 'Pond',
      streamTitle: 'Evening',
    })
    expect(vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === 'open_channel')).toHaveLength(1)
  } finally {
    app.unmount()
  }
})

test('a live badge and its count stay visible throughout a delayed refresh', async () => {
  let finish!: (reply: typeof ready) => void
  const read = vi
    .fn()
    .mockResolvedValueOnce(ready)
    .mockImplementation(
      () =>
        new Promise((resolve) => {
          finish = resolve
        }),
    )
  const { app } = desktop(read)
  try {
    await flushPromises()
    const count = app.get('nav .count')
    await vi.advanceTimersByTimeAsync(60_000)
    expect(count.element.isSameNode(app.get('nav .count').element)).toBe(true)
    finish({ ...ready, streams: [{ ...ready.streams[0], viewerCount: 9 }] })
    await flushPromises()
    expect(count.text()).toContain('9')
  } finally {
    app.unmount()
  }
})

test('retrying the same Twitch account preserves live badges and sidebar order', async () => {
  const saved = [{ ...lily, membershipId: 'offline' }, fern, pond]
  const { app, account, batches } = desktop(
    () => ({ kind: 'ready', streams: [ready.streams[0], { id: fern.id, viewerCount: 12 }] }),
    [],
    saved,
  )
  const entries = () => app.findAll('nav button[aria-haspopup="menu"]')
  const order = () => entries().map((entry) => entry.attributes('aria-label'))

  try {
    await flushPromises()
    const before = order()
    expect(before).toEqual(['Open fern chat', 'Open pond chat', 'Open lily chat'])
    expect(entries().filter((entry) => entry.text().includes('LIVE'))).toHaveLength(2)

    await vi.advanceTimersByTimeAsync(15_000)
    account({ kind: 'retrying', viewer: { id: '9', login: 'me' } })
    await flushPromises()
    expect(entries().filter((entry) => entry.text().includes('LIVE'))).toHaveLength(2)
    expect(order()).toEqual(before)
    expect(app.get('nav [aria-label="Open pond chat"]').attributes('data-tooltip')).toContain(
      'By the pond',
    )

    await vi.advanceTimersByTimeAsync(1_000)
    account({ kind: 'signed-in', viewer: { id: '9', login: 'me' } })
    await flushPromises()
    expect(order()).toEqual(before)
    expect(batches()).toHaveLength(1)

    await vi.advanceTimersByTimeAsync(44_000)
    expect(batches()).toHaveLength(2)
    expect(order()).toEqual(before)
  } finally {
    app.unmount()
  }
})

test.each<AccountStatus>([
  { kind: 'signed-out' },
  { kind: 'reauthorization-required' },
  { kind: 'retrying', viewer: null },
  { kind: 'retrying', viewer: { id: '24', login: 'other' } },
])("a $kind account change does not retain the previous viewer's live metadata", async (state) => {
  const read = vi
    .fn()
    .mockResolvedValueOnce(ready)
    .mockImplementation(() => new Promise(() => {}))
  const { app, account } = desktop(read)

  try {
    await flushPromises()
    const rail = app.get('nav [aria-label="Open pond chat"]')
    expect(rail.text()).toContain('LIVE')

    account(state)
    await flushPromises()
    expect(rail.text()).not.toContain('LIVE')
    expect(rail.attributes('data-tooltip')).not.toContain('By the pond')
  } finally {
    app.unmount()
  }
})

test('a start during a delayed baseline survives a stale broadcast in the directory', async () => {
  const old = { ...ready.streams[0], streamId: 'morning' }
  let finish!: (result: unknown) => void
  const read = vi
    .fn()
    .mockResolvedValueOnce({ kind: 'ready', streams: [old] })
    .mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          finish = resolve
        }),
    )
    .mockResolvedValue({ kind: 'ready', streams: [old] })
  const { app, deliver } = desktop(read, undefined, [{ ...pond, keepConnection: true }, fern])
  try {
    await flushPromises()
    deliver('pond', { kind: 'stream-watch', active: true })
    deliver('pond', { kind: 'stream-online', streamId: 'evening' })
    finish({ kind: 'ready', streams: [] })
    await flushPromises()
    await vi.advanceTimersByTimeAsync(120_000)
    const alerts = vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === 'notify_go_live')
    expect(alerts).toEqual([
      ['notify_go_live', { channelLogin: 'pond', channelName: 'Pond', streamTitle: '' }],
    ])
  } finally {
    app.unmount()
  }
})

test('watched offline rooms stay idle and a pushed start wakes only its own room', async () => {
  const streams: { id: string; streamId: string; title: string; viewerCount: number }[] = []
  const { app, batches, deliver } = desktop(
    () => ({ kind: 'ready', streams }),
    undefined,
    [pond, fern].map((room) => ({ ...room, keepConnection: true })),
  )
  const alerts = () => vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === 'notify_go_live')
  try {
    await flushPromises()
    for (const room of [pond, fern]) deliver(room.login, { kind: 'stream-watch', active: true })
    await flushPromises()
    const initial = batches().length
    await vi.advanceTimersByTimeAsync(600_000)
    expect(batches()).toHaveLength(initial)
    expect(alerts()).toHaveLength(0)

    streams.push({ id: fern.id, streamId: 'art', title: 'Sketching', viewerCount: 8 })
    deliver('fern', { kind: 'stream-online', streamId: 'art' })
    await flushPromises()
    expect(batches().at(-1)).toMatchObject({ broadcasterIds: [fern.id] })
    expect(alerts()).toEqual([
      ['notify_go_live', { channelLogin: 'fern', channelName: 'Fern', streamTitle: 'Sketching' }],
    ])
    deliver('fern', { kind: 'stream-online', streamId: 'art' })
    expect(batches()).toHaveLength(initial + 1)

    const hidden = vi.spyOn(document, 'hidden', 'get').mockReturnValue(true)
    document.dispatchEvent(new Event('visibilitychange'))
    await vi.advanceTimersByTimeAsync(600_000)
    expect(batches()).toHaveLength(initial + 1)
    hidden.mockRestore()
    document.dispatchEvent(new Event('visibilitychange'))
    await flushPromises()
    expect(batches()).toHaveLength(initial + 2)
    expect(batches().at(-1)).toMatchObject({ broadcasterIds: [fern.id] })

    deliver('pond', { kind: 'stream-watch', active: false })
    await flushPromises()
    await vi.advanceTimersByTimeAsync(60_000)
    expect(batches().at(-1)).toMatchObject({ broadcasterIds: [pond.id, fern.id] })
    expect(alerts()).toHaveLength(1)
  } finally {
    vi.restoreAllMocks()
    app.unmount()
  }
})

test('each joined broadcast alerts once across refresh failures and a fresh sign-in starts quietly', async () => {
  const stream = (id: string, streamId: string) => ({ id, streamId, title: streamId })
  const first = stream(pond.id, 'Morning')
  const second = stream(fern.id, 'Painting')
  const read = vi
    .fn()
    .mockRejectedValueOnce(new Error('Unavailable'))
    .mockResolvedValueOnce({ kind: 'rate-limited', retryAt: 0 })
    .mockResolvedValueOnce({ kind: 'ready', streams: [first] })
    .mockResolvedValueOnce({ kind: 'ready', streams: [first, second] })
    .mockRejectedValueOnce(new Error('Unavailable'))
    .mockResolvedValueOnce({ kind: 'ready', streams: [] })
    .mockResolvedValueOnce({
      kind: 'ready',
      streams: [first, { ...second, title: 'Changed title' }],
    })
    .mockResolvedValueOnce({ kind: 'ready', streams: [stream(pond.id, 'Evening'), second] })
    .mockResolvedValue({ kind: 'ready', streams: [stream(pond.id, 'Another day')] })
  const { app, account } = desktop(read)
  const alerts = () =>
    vi
      .mocked(invoke)
      .mock.calls.filter(([command]) => command === 'notify_go_live')
      .map(([, args]) => args)

  try {
    await flushPromises()
    await vi.advanceTimersByTimeAsync(61_000)
    expect(alerts()).toEqual([])

    await vi.advanceTimersByTimeAsync(60_000)
    const fernAlert = { channelLogin: 'fern', channelName: 'Fern', streamTitle: 'Painting' }
    expect(alerts()).toEqual([fernAlert])

    await vi.advanceTimersByTimeAsync(180_000)
    expect(alerts()).toEqual([fernAlert])
    await vi.advanceTimersByTimeAsync(60_000)
    expect(alerts()).toEqual([
      fernAlert,
      { channelLogin: 'pond', channelName: 'Pond', streamTitle: 'Evening' },
    ])

    account({ kind: 'signed-out' })
    await flushPromises()
    account({ kind: 'signed-in', viewer: { id: '24', login: 'me_again' } })
    await flushPromises()
    expect(alerts()).toHaveLength(2)
  } finally {
    app.unmount()
  }
})

test('hidden Twitch windows refresh categories for opted-in live rooms with start coverage', async () => {
  let gameName = 'Art'
  const read = () => ({
    kind: 'ready',
    streams: [pond, fern].map(({ id }) => ({ id, streamId: `live-${id}`, gameName })),
  })
  const { app, batches, deliver } = desktop(
    read,
    [],
    [
      { ...pond, keepConnection: true, categoryChangeNotifications: true },
      { ...fern, keepConnection: true },
    ],
  )

  try {
    await flushPromises()
    for (const room of [pond, fern]) deliver(room.login, { kind: 'stream-watch', active: true })
    await flushPromises()
    expect(invoke).not.toHaveBeenCalledWith('notify_category_change', expect.anything())

    vi.spyOn(document, 'hidden', 'get').mockReturnValue(true)
    document.dispatchEvent(new Event('visibilitychange'))
    gameName = 'Chess'
    await vi.advanceTimersByTimeAsync(60_000)
    expect(batches().at(-1)).toMatchObject({ broadcasterIds: [pond.id] })
    expect(
      vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === 'notify_category_change'),
    ).toEqual([['notify_category_change', { channelName: 'Pond', categoryName: 'Chess' }]])
  } finally {
    vi.restoreAllMocks()
    app.unmount()
  }
})

test('a blank stream field keeps the available game from the channel description', async () => {
  const { app } = desktop(() => ({
    kind: 'ready',
    streams: [{ id: '51', title: 'Live match', gameName: ' ', viewerCount: 1 }],
    channelInfo: [{ id: '51', title: 'Last match', gameName: 'Chess' }],
  }))

  try {
    await flushPromises()
    const title = app.get('nav [aria-label="Open pond chat"]').attributes('data-tooltip')

    expect(title).toContain('Live match')
    expect(title).toContain('Chess')
    expect(app.get('nav [aria-label="Open pond chat"]').attributes('aria-description')).toContain(
      '1 viewer',
    )
  } finally {
    app.unmount()
  }
})

test('a search started before the minute refresh cannot replace the newer live snapshot', async () => {
  let finishSearch!: (rows: TwitchChannelResult[]) => void
  const { app } = desktop(
    () => ready,
    () =>
      new Promise((resolve) => {
        finishSearch = resolve
      }),
  )
  const rail = () => app.get('nav [aria-label="Open pond chat"]')

  try {
    await flushPromises()
    await vi.advanceTimersByTimeAsync(59_000)
    await app.get('button[aria-label="Search chats"]').trigger('click')
    await app.get('[aria-label="Search chats"][role="dialog"] input').setValue('pond')
    await vi.advanceTimersByTimeAsync(1_000)
    finishSearch([{ ...pond, isLive: false, title: 'Before the stream' }])
    await flushPromises()
    expect(rail().attributes('aria-description')).toContain('0 viewers')
    expect(rail().attributes('data-tooltip')).toContain('By the pond')
  } finally {
    app.unmount()
  }
})

test('offline channel details stay readable when their live status expires', async () => {
  const { app } = desktop(
    () => ({
      ...ready,
      channelInfo: [{ id: '72', title: 'Forest walk', gameName: 'Art' }],
    }),
    [{ ...fern, isLive: false, title: 'Forest walk', gameName: 'Art' }],
  )
  const rail = () => app.get('nav [aria-label="Open fern chat"]')

  try {
    await flushPromises()
    expect(rail().attributes('data-tooltip')).toContain('Forest walk')
    await app.get('button[aria-label="Search chats"]').trigger('click')
    await app.get('[aria-label="Search chats"][role="dialog"] input').setValue('fern')
    await vi.advanceTimersByTimeAsync(250)
    expect(rail().attributes('aria-description')).toContain('Offline')
    await vi.advanceTimersByTimeAsync(60_000)
    expect(rail().attributes('aria-description')).not.toContain('Offline')
    expect(rail().attributes('data-tooltip')).toContain('Forest walk')
    expect(rail().attributes('data-tooltip')).toContain('Art')
    expect(vi.mocked(invoke)).toHaveBeenCalledWith('get_channel_streams', {
      viewerId: '9',
      broadcasterIds: ['51', '72'],
      detailIds: ['51', '72'],
    })
    expect(vi.mocked(invoke)).toHaveBeenLastCalledWith('get_channel_streams', {
      viewerId: '9',
      broadcasterIds: ['51', '72'],
    })
  } finally {
    app.unmount()
  }
})

test('a full first batch yields to waiting channels when the bucket reopens', async () => {
  const saved = Array.from({ length: 101 }, (_, index) => ({
    id: String(index + 1),
    login: `room${index + 1}`,
    displayName: `Room ${index + 1}`,
    membershipId: String(index + 1),
    avatarUrl: '',
  }))
  const read = () => ({ ...ready, retryAt: Math.floor(Date.now() / 1000) + 120 })
  const { app, batches } = desktop(read, [], saved)
  vi.setSystemTime(new Date('2026-11-28T12:00:00Z'))

  try {
    await flushPromises()
    expect(batches()).toMatchObject([
      { viewerId: '9', broadcasterIds: saved.slice(0, 100).map((channel) => channel.id) },
    ])
    const rail = app.get('nav [aria-label="Open room51 chat"]')
    expect(rail.attributes('aria-description')).toContain('0 viewers')
    await vi.advanceTimersByTimeAsync(60_000)
    expect(rail.attributes('aria-description')).not.toContain('viewers')
    expect(batches()).toHaveLength(1)
    await vi.advanceTimersByTimeAsync(60_000)
    expect(batches()).toHaveLength(2)
    expect(batches()[1]).toMatchObject({ broadcasterIds: expect.arrayContaining(['101']) })
  } finally {
    app.unmount()
  }
})

test('a delayed stream reply cannot bring back a count after search confirms the channel went offline', async () => {
  let finish!: (reply: typeof ready) => void
  const { app } = desktop(
    () =>
      new Promise((resolve) => {
        finish = resolve
      }),
    [{ ...pond, isLive: false }],
  )
  const rail = () => app.get('nav [aria-label="Open pond chat"]')

  try {
    await flushPromises()
    await app.get('button[aria-label="Search chats"]').trigger('click')
    await app.get('[aria-label="Search chats"][role="dialog"] input').setValue('p')
    await vi.advanceTimersByTimeAsync(250)
    expect(rail().attributes('aria-description')).toContain('Offline')
    finish(ready)
    await flushPromises()
    expect(rail().attributes('aria-description')).toContain('Offline')
    expect(rail().attributes('aria-description')).not.toContain('0 viewers')
  } finally {
    app.unmount()
  }
})

test('signed-in Home reuses the joined stream read and batches only new broadcaster IDs', async () => {
  const { app, batches } = desktop()

  try {
    await flushPromises()
    expect(batches()).toMatchObject([{ viewerId: '9', broadcasterIds: ['51', '72'] }])
    await app.get('button[aria-label="Search chats"]').trigger('click')
    await app.get('[aria-label="Search chats"][role="dialog"] input').setValue('p')
    await vi.advanceTimersByTimeAsync(250)
    await flushPromises()
    expect(batches()).toMatchObject([
      { viewerId: '9', broadcasterIds: ['51', '72'] },
      { viewerId: '9', broadcasterIds: ['83'] },
    ])
    await app.get('[aria-label="Search chats"][role="dialog"] input').setValue('po')
    await vi.advanceTimersByTimeAsync(250)
    await flushPromises()
    expect(batches()).toHaveLength(2)
  } finally {
    app.unmount()
  }
})

test('a failed minute refresh drops the old audience without disturbing the open chat', async () => {
  const read = vi
    .fn()
    .mockResolvedValueOnce(ready)
    .mockRejectedValueOnce(new Error('Offline'))
    .mockResolvedValue(ready)
  const { app, batches } = desktop(read)
  const rail = () => app.get('nav [aria-label="Open pond chat"]')

  try {
    await flushPromises()
    expect(rail().attributes('aria-description')).toContain('0 viewers')
    await rail().trigger('click')
    await draftField(app).fill('draft stays here')
    await vi.advanceTimersByTimeAsync(60_000)
    expect(rail().attributes('aria-description')).not.toContain('viewers')
    expect(rail().text()).not.toContain('Offline')
    expect(draftField(app).text).toBe('draft stays here')
    await vi.advanceTimersByTimeAsync(60_000)
    expect(rail().attributes('aria-description')).toContain('0 viewers')
    expect(batches()).toHaveLength(3)
    expect(
      vi.mocked(invoke).mock.calls.filter(([command]) => command === 'open_channel'),
    ).toHaveLength(1)
  } finally {
    app.unmount()
  }
})

test('new search IDs wait with the joined channels until Twitch resets the bucket', async () => {
  const read = vi
    .fn()
    .mockImplementationOnce(() => ({
      kind: 'rate-limited',
      retryAt: Math.floor(Date.now() / 1000) + 120,
    }))
    .mockResolvedValue(ready)
  const { app, batches } = desktop(read)
  vi.setSystemTime(Math.ceil(Date.now() / 1000) * 1000)

  try {
    await flushPromises()
    await app.get('button[aria-label="Search chats"]').trigger('click')
    await app.get('[aria-label="Search chats"][role="dialog"] input').setValue('p')
    await vi.advanceTimersByTimeAsync(119_999)
    expect(batches()).toHaveLength(1)
    await vi.advanceTimersByTimeAsync(1)
    expect(batches().at(-1)).toMatchObject({ viewerId: '9', broadcasterIds: ['51', '72', '83'] })
  } finally {
    app.unmount()
  }
})

test('an already elapsed reset retries without waiting another refresh interval', async () => {
  const read = vi
    .fn()
    .mockImplementationOnce(() => ({
      kind: 'rate-limited',
      retryAt: Math.floor(Date.now() / 1000),
    }))
    .mockResolvedValue(ready)
  const { app, batches } = desktop(read)

  try {
    await flushPromises()
    await vi.advanceTimersByTimeAsync(1_000)
    expect(batches()).toHaveLength(2)
    expect(app.get('nav [aria-label="Open pond chat"]').attributes('aria-description')).toContain(
      '0 viewers',
    )
  } finally {
    app.unmount()
  }
})

test('a reply from before sign-out cannot replace a new stream snapshot for the same viewer', async () => {
  let finish!: (reply: typeof ready) => void
  const read = vi
    .fn()
    .mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          finish = resolve
        }),
    )
    .mockResolvedValue(ready)
  const { app, batches, account } = desktop(read)
  const rail = () => app.get('nav [aria-label="Open pond chat"]')

  try {
    await flushPromises()
    account({ kind: 'signed-out' })
    await flushPromises()
    expect(rail().find('.count').exists()).toBe(false)
    account({ kind: 'signed-in', viewer: { id: '9', login: 'me' } })
    await flushPromises()
    finish({ kind: 'ready', streams: [{ id: '51', viewerCount: 99, title: 'Previous session' }] })
    await flushPromises()
    expect(rail().attributes('aria-description')).toContain('0 viewers')
    expect(rail().attributes('data-tooltip')).not.toContain('Previous session')
    expect(batches()).toHaveLength(2)
  } finally {
    app.unmount()
  }
})
