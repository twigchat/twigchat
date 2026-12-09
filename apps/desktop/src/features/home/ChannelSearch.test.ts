import { invoke } from '@tauri-apps/api/core'
import { mount } from '@vue/test-utils'
import { afterEach, expect, test, vi } from 'vitest'
import ChannelSearch from './ChannelSearch.vue'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))

afterEach(() => {
  vi.useRealTimers()
  vi.mocked(invoke).mockReset()
})

const signedIn = {
  desktop: true,
  viewerId: '7',
  guestAvailable: false,
  joinedChannels: [],
}

test('switching searches clears the other field and discards late Twitch matches', async () => {
  vi.useFakeTimers()
  let finish!: (channels: unknown[]) => void
  vi.mocked(invoke).mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        finish = resolve
      }),
  )
  const saved = {
    id: '51',
    login: 'pond',
    displayName: 'Twitch Pond',
    avatarUrl: '',
    membershipId: 't',
  }
  const kick = { ...saved, platform: 'kick' as const, displayName: 'Kick Pond', membershipId: 'k' }
  const search = mount(ChannelSearch, { props: { ...signedIn, joinedChannels: [saved, kick] } })

  try {
    const [twitch, kickInput] = search.findAll('input')
    await twitch.setValue('pond')
    await vi.advanceTimersByTimeAsync(300)
    await kickInput.setValue('pond')
    finish([saved])
    await vi.advanceTimersByTimeAsync(0)
    expect(twitch.element.value).toBe('')
    expect(search.findAll('ul')).toHaveLength(1)
    expect(search.get('li').text()).toContain('Kick Pond')
    expect(search.get('[role="status"]').text()).toContain('channel name to watch')
    expect(search.get('[role="status"]').text()).toContain('Live Kick chat is unavailable')
    expect(search.findAll('a')).toHaveLength(0)
    expect(search.findAll('button').map((button) => button.text())).not.toContain(
      'Set up Kick chat',
    )
    expect(search.emitted('search-results')?.at(-1)).toEqual([[]])
    await search.findAll('form')[1].trigger('submit')
    expect(search.emitted('watch-kick')).toEqual([['pond']])
    expect(search.emitted('join')).toBeUndefined()
    await search.setProps({ playingChannelKey: 'kick:pond' })
    await search.findAll('form')[1].trigger('submit')
    expect(search.emitted('close-stream')).toHaveLength(1)
  } finally {
    search.unmount()
  }
})

test('a Kick lookup can show stream details while the sidebar has no confirmed status', async () => {
  vi.useFakeTimers()
  const channel = {
    platform: 'kick' as const,
    id: '51',
    login: 'pond',
    displayName: 'Pond',
    avatarUrl: '',
  }
  vi.mocked(invoke).mockResolvedValue([{ ...channel, title: 'Last broadcast', isLive: false }])
  const search = mount(ChannelSearch, {
    props: {
      ...signedIn,
      kickDirectoryKey: 'direct',
      joinedChannels: [{ ...channel, membershipId: 'k' }],
      streams: new Map([['kick:51', {}]]),
    },
  })
  try {
    await search.get('[placeholder="Search Kick chats"]').setValue('pond')
    await vi.advanceTimersByTimeAsync(250)
    const match = search.get('[aria-label="Matching Kick channels"] button')
    expect(match.text()).toContain('Offline')
    expect(match.text()).toContain('Last broadcast')
  } finally {
    search.unmount()
  }
})

test('signed-in search shows current stream details and reports which search results are visible', async () => {
  vi.useFakeTimers()
  const fern = { id: '16', login: 'fern', displayName: 'Fern', avatarUrl: '', isLive: true }
  const pond = { id: '27', login: 'pond', displayName: 'Pond', avatarUrl: '', isLive: false }
  vi.mocked(invoke).mockResolvedValue([fern, pond])
  const streams = new Map([
    [fern.id, { live: true, viewerCount: 0, title: 'Under the canopy', gameName: 'Art' }],
    [pond.id, { live: false }],
  ])
  const search = mount(ChannelSearch, { props: { ...signedIn, streams } })

  try {
    await search.get('input').setValue('f')
    await vi.advanceTimersByTimeAsync(300)
    const [first, second] = search.findAll('li button')

    expect(search.emitted('search-results')?.at(-1)).toEqual([[fern, pond], expect.any(Number)])
    expect(first.text()).toContain('0 viewers')
    expect(first.text()).toContain('Live')
    expect(first.text()).toContain('Under the canopy')
    expect(first.text()).toContain('Art')
    expect(second.text()).toContain('Offline')
    expect(second.text()).not.toContain('viewers')

    await search.setProps({ streams: new Map() })
    expect(first.text()).toContain('Fern')
    expect(first.text()).not.toMatch(/Live|viewers|Under the canopy/)
    expect(second.text()).not.toContain('Offline')
    await search.get('input').setValue('')
    expect(search.emitted('search-results')?.at(-1)).toEqual([[]])
  } finally {
    search.unmount()
  }
})

test('typing a partial name suggests channels and lets the viewer open one by identity', async () => {
  vi.useFakeTimers()
  const fern = {
    id: '16',
    login: 'ferngarden',
    displayName: '蕨の庭',
    avatarUrl: 'https://static-cdn.jtvnw.net/fern.png',
  }
  vi.mocked(invoke).mockResolvedValue([fern])
  const search = mount(ChannelSearch, { props: signedIn })

  try {
    await search.get('input').setValue('F')
    await search.get('input').setValue(' FeR ')
    expect(invoke).not.toHaveBeenCalled()
    await vi.advanceTimersByTimeAsync(350)
    expect(vi.mocked(invoke).mock.calls).toEqual([
      ['search_twitch_channels', { viewerId: '7', query: 'FeR' }],
    ])
    const row = search.get('li button')
    expect(row.text()).toContain('蕨の庭')
    expect(row.text()).toContain('@ferngarden')
    expect(row.get('img').attributes('src')).toBe(fern.avatarUrl)
    await row.trigger('click')
    expect(search.emitted('open-result')).toEqual([[fern]])
  } finally {
    search.unmount()
  }
})

test('signed-in search opens saved matches immediately and merges Twitch profiles by broadcaster ID', async () => {
  vi.useFakeTimers()
  const saved = { id: '1', membershipId: 'm1', login: 'pond', displayName: 'Pond', avatarUrl: '' }
  const renamed = { id: '1', login: 'pond_art', displayName: 'Pond Art', avatarUrl: '' }
  const newOwner = { id: '2', login: 'pond', displayName: 'New Pond', avatarUrl: '' }
  vi.mocked(invoke).mockResolvedValueOnce([newOwner, renamed]).mockRejectedValueOnce(new Error())
  const search = mount(ChannelSearch, { props: { ...signedIn, joinedChannels: [saved] } })
  const input = search.get('input')

  try {
    await input.setValue('po')
    await search.get('li button').trigger('click')
    expect(search.emitted('open-joined')).toEqual([[saved]])
    expect(invoke).not.toHaveBeenCalled()
    await vi.advanceTimersByTimeAsync(300)

    const rows = search.findAll('li button')
    expect(rows).toHaveLength(2)
    expect(rows[0].text()).toContain('Pond Art')
    expect(rows[1].text()).not.toContain('Joined')
    await rows[0].trigger('click')
    await rows[1].trigger('click')
    expect(search.emitted('open-result')).toEqual([[renamed], [newOwner]])

    await input.setValue('pond')
    await vi.advanceTimersByTimeAsync(300)
    expect(search.get('[role="status"]').text()).toContain('Showing matching saved channels')
    await search.get('li button').trigger('click')
    expect(search.emitted('open-joined')).toEqual([[saved], [saved]])
    expect(invoke).toHaveBeenCalledTimes(2)
  } finally {
    search.unmount()
  }
})

test('search ignores late replies after the query or signed-in viewer changes', async () => {
  vi.useFakeTimers()
  const old = { id: '11', login: 'fern', displayName: 'Old reply', avatarUrl: '' }
  const current = { id: '12', login: 'pond', displayName: 'Current reply', avatarUrl: '' }
  let finishOldQuery!: (channels: unknown) => void
  let failOldViewer!: (reason: Error) => void
  vi.mocked(invoke)
    .mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          finishOldQuery = resolve
        }),
    )
    .mockImplementationOnce(
      () =>
        new Promise((_, reject) => {
          failOldViewer = reject
        }),
    )
    .mockResolvedValueOnce([current])
  const search = mount(ChannelSearch, { props: signedIn })

  try {
    await search.get('input').setValue('fern')
    await vi.advanceTimersByTimeAsync(350)
    await search.get('input').setValue('pond')
    await vi.advanceTimersByTimeAsync(350)
    finishOldQuery([old])
    await vi.advanceTimersByTimeAsync(0)
    expect(search.find('li').exists()).toBe(false)

    await search.setProps({ viewerId: '8' })
    await vi.advanceTimersByTimeAsync(350)
    expect(invoke).toHaveBeenLastCalledWith('search_twitch_channels', {
      viewerId: '8',
      query: 'pond',
    })
    expect(search.get('li').text()).toContain('Current reply')
    failOldViewer(new Error('old request failed'))
    await vi.advanceTimersByTimeAsync(0)
    expect(search.find('[role="status"]').exists()).toBe(false)
    expect(search.get('li').text()).toContain('Current reply')

    await search.setProps({ viewerId: undefined, guestAvailable: true })
    await search.get('input').setValue('saved')
    await vi.advanceTimersByTimeAsync(350)
    expect(search.get('[role="status"]').text()).toBe('No matching saved channels.')
    expect(invoke).toHaveBeenCalledTimes(3)
  } finally {
    search.unmount()
  }
})

test('empty and failed Twitch searches leave exact-login submission available', async () => {
  vi.useFakeTimers()
  vi.mocked(invoke).mockResolvedValueOnce([]).mockRejectedValueOnce(new Error('unavailable'))
  const saved = {
    id: '11',
    membershipId: 'first',
    login: 'pond',
    displayName: 'Pond',
    avatarUrl: '',
  }
  const search = mount(ChannelSearch, { props: { ...signedIn, joinedChannels: [saved] } })

  try {
    await search.get('input').setValue('FERN')
    await vi.advanceTimersByTimeAsync(350)
    expect(search.get('[role="status"]').text()).toContain('No matching Twitch channels')
    await search.get('form').trigger('submit')

    await search.get('input').setValue('POND')
    await vi.advanceTimersByTimeAsync(350)
    expect(search.get('[role="status"]').text()).toContain("Couldn't search Twitch")
    await search.get('form').trigger('submit')
    expect(search.emitted('join')).toEqual([['fern'], ['pond']])
    expect(search.emitted('open-joined')).toBeUndefined()
  } finally {
    search.unmount()
  }
})

test('signed-out search filters saved names and opens a new login only on submit', async () => {
  const fern = {
    id: '10',
    membershipId: 'fern-member',
    login: 'ferngarden',
    displayName: '蕨の庭',
    avatarUrl: '',
  }
  const pond = {
    id: '20',
    membershipId: 'pond-member',
    login: 'river_pond',
    displayName: 'River Pond',
    avatarUrl: '',
  }
  const search = mount(ChannelSearch, {
    props: { desktop: true, guestAvailable: true, joinedChannels: [fern, pond] },
  })
  const query = search.get('input')

  await query.setValue('蕨')
  expect(search.get('ul').text()).toContain('蕨の庭')
  expect(search.get('ul').text()).not.toContain('River Pond')
  expect(search.get('button[type="submit"]').attributes('disabled')).toBeDefined()
  await search.get('li button').trigger('click')
  expect(search.emitted('open-joined')).toEqual([[fern]])

  await query.setValue('_POND')
  expect(search.get('li').text()).toContain('River Pond')
  await query.setValue(' Fresh_Room ')
  expect(search.find('li').exists()).toBe(false)
  expect(search.emitted('join')).toBeUndefined()
  expect(search.get('button[type="submit"]').text()).toBe('Add')
  await search.get('form').trigger('submit')
  expect(search.emitted('join')).toEqual([['fresh_room']])

  const signIn = search
    .findAll('button')
    .find((button) => button.text() === 'Sign in to search Twitch')
  expect(signIn).toBeDefined()
  await signIn!.trigger('click')
  expect(search.emitted('account')).toHaveLength(1)

  await search.setProps({ guestAvailable: false })
  expect(search.get('button[type="submit"]').attributes('disabled')).toBeDefined()
  await search.get('form').trigger('submit')
  expect(search.emitted('join')).toHaveLength(1)
  search.unmount()
})
