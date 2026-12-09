import { invoke } from '@tauri-apps/api/core'
import { afterEach, expect, test, vi } from 'vitest'
import { effectScope, ref, shallowRef } from 'vue'
import { useProfileAvatars } from './profileAvatars'
import type { ChannelAccess } from './useTwitchAccount'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))

function desktop() {
  vi.useFakeTimers()
  vi.mocked(invoke).mockReset()
  const scope = effectScope()
  const access = shallowRef<ChannelAccess>({
    kind: 'viewer',
    viewerId: '42',
    viewerLogin: 'fern',
    generation: 1,
  })
  const profiles = scope.run(() =>
    useProfileAvatars(
      access,
      ref([
        {
          id: '51',
          login: 'pond',
          displayName: 'Pond',
          membershipId: 'saved',
          avatarUrl: 'pond.png',
        },
      ]),
    ),
  )!

  return { scope, access, profiles }
}

afterEach(() => vi.useRealTimers())

test('groups displayed IDs, reuses saved photos and waits for Twitch before the next batch', async () => {
  const { scope, profiles } = desktop()
  const ids = Array.from({ length: 105 }, (_, i) => String(i + 100))
  const reset = Math.floor(Date.now() / 1_000) + 30
  vi.mocked(invoke)
    .mockResolvedValueOnce({ avatars: {}, retryAt: reset })
    .mockResolvedValue({ avatars: {} })

  try {
    profiles.show('51')
    expect(profiles.url('51')).toBe('pond.png')
    for (const id of ids) profiles.show(id)
    const hideDuplicate = profiles.show(ids[0])
    hideDuplicate()
    const hideBeforeLookup = profiles.show('900')
    hideBeforeLookup()
    await vi.advanceTimersByTimeAsync(5_000)
    expect(invoke).toHaveBeenCalledTimes(1)
    expect(invoke).toHaveBeenCalledWith('get_profile_avatars', {
      viewerId: '42',
      userIds: ids.slice(0, 100),
    })
    await vi.advanceTimersByTimeAsync(60_000)
    expect(invoke).toHaveBeenCalledTimes(2)
    expect(invoke).toHaveBeenLastCalledWith('get_profile_avatars', {
      viewerId: '42',
      userIds: ids.slice(100),
    })
  } finally {
    scope.stop()
  }
})

test('an old account lookup cannot fill a new session or stop its retry after an outage', async () => {
  const { scope, profiles, access } = desktop()
  let finish!: (result: unknown) => void
  vi.mocked(invoke)
    .mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          finish = resolve
        }),
    )
    .mockRejectedValueOnce(new Error('offline'))
    .mockResolvedValue({ avatars: { '7': 'fresh.png' } })

  try {
    profiles.show('7')
    await vi.advanceTimersByTimeAsync(200)
    access.value = { kind: 'viewer', viewerId: '87', viewerLogin: 'reed', generation: 2 }
    finish({ avatars: { '7': 'stale.png' } })
    await vi.advanceTimersByTimeAsync(1_000)
    expect(profiles.url('7')).toBeUndefined()
    expect(invoke).toHaveBeenCalledTimes(2)
    await vi.advanceTimersByTimeAsync(60_000)
    expect(profiles.url('7')).toBe('fresh.png')
    expect(invoke).toHaveBeenLastCalledWith('get_profile_avatars', {
      viewerId: '87',
      userIds: ['7'],
    })
  } finally {
    scope.stop()
  }
})

test('guests make no Kick avatar requests and signing in batches visible senders', async () => {
  const { scope, profiles, access } = desktop()
  access.value = { kind: 'guest', platform: 'kick', generation: 1 }
  vi.mocked(invoke).mockResolvedValue({ '7': 'fixture-avatar.png' })

  try {
    profiles.show('7')
    profiles.show('8')
    await vi.advanceTimersByTimeAsync(60_000)
    expect(invoke).not.toHaveBeenCalled()
    expect(profiles.pending('7')).toBe(false)

    access.value = {
      kind: 'viewer',
      platform: 'kick',
      viewerId: '42',
      viewerLogin: 'fern',
      generation: 2,
    }
    await vi.advanceTimersByTimeAsync(500)
    expect(invoke).toHaveBeenCalledExactlyOnceWith('get_kick_profile_avatars', {
      viewerId: '42',
      userIds: ['7', '8'],
    })
    expect(profiles.url('7')).toBe('fixture-avatar.png')
  } finally {
    scope.stop()
  }
})
