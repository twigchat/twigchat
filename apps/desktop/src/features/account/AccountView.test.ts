// @vitest-environment jsdom
import { Channel, invoke } from '@tauri-apps/api/core'
import { enableAutoUnmount, flushPromises, mount, type VueWrapper } from '@vue/test-utils'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import outcomes from '../../../tests/fixtures/sign-in.json'
import App from '../../App.vue'
import type { KickAccount } from './useKickAccount'
import type { AccountStatus } from './useTwitchAccount'

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
  isTauri: () => true,
  Channel: class {
    constructor(readonly onmessage: (event: null) => void) {}
  },
}))

const command = vi.fn()
const signedIn = { kind: 'signed-in', viewer: outcomes.viewer, generation: 1 } as const
let initialAccount: AccountStatus
let initialKick: NonNullable<KickAccount['status']['value']>
let observer: Channel<AccountStatus & { generation?: number }>

enableAutoUnmount(afterEach)

beforeEach(() => {
  initialAccount = { kind: 'signed-out' }
  initialKick = {
    configured: false,
    publicClient: false,
    directChat: false,
    clientId: null,
    selected: null,
    saved: [],
  }
  command.mockReset()
  vi.mocked(invoke)
    .mockReset()
    .mockImplementation(async (name, args) => {
      if (name === 'list_joined_channels') return []
      if (name === 'list_saved_accounts') return []
      if (name === 'kick_account_status') return initialKick
      if (name === 'get_notepad') return {}
      if (name === 'set_chat_focused') return
      if (name === 'set_stream_link_pane' || name === 'fit_stream_window') return
      if (name === 'get_chat_filters') return { terms: [], users: [], weebFilter: false }
      if (name === 'get_profile_avatars') return { avatars: {} }
      if (name === 'get_chat_appearance')
        return { layout: 'stacked', showAvatars: true, repeatIntervalMs: 1500 }

      if (
        name === 'observe_account' &&
        args &&
        'onChange' in args &&
        args.onChange instanceof Channel
      ) {
        observer = args.onChange
        observer.onmessage({ ...initialAccount, generation: 0 })
        return
      }

      return command(name, args)
    })
})

async function openAccount() {
  const app = mount(App)

  await flushPromises()
  await buttonNamed(app, 'Open Account').trigger('click')

  return app
}

async function openSignIn() {
  const app = await openAccount()

  await buttonNamed(app, 'Twitch accounts').trigger('click')

  return app
}

function buttonNamed(view: VueWrapper, name: string) {
  const button = view
    .findAll('button')
    .find((item) => (item.attributes('aria-label') ?? item.text()) === name)

  if (!button) {
    throw new Error(`Expected a button named "${name}"`)
  }

  return button
}

function pending<T>() {
  let resolve!: (value: T) => void
  let reject!: (reason: string) => void

  const promise = new Promise<T>((accept, fail) => {
    resolve = accept
    reject = fail
  })

  return { promise, resolve, reject }
}

test('the guides are available from Account while signed out', async () => {
  const app = await openAccount()

  expect(app.find('[aria-label="Open Twitch Drops"]').exists()).toBe(false)
  await buttonNamed(app, 'Guides').trigger('click')
  await buttonNamed(app, 'Channel points and drops').trigger('click')
  expect(app.get('[aria-label="Channel points and drops"]').text()).toContain('Stream links')
  await buttonNamed(app, 'Ad blockers').trigger('click')
  const guide = app.get('[aria-label="Ad blockers"]')
  expect(guide.text()).toContain('vaft')
  const link = guide.get('a')
  expect(link.attributes('href')).toBe('https://github.com/ryanbr/TwitchAdSolutions')
  await link.trigger('click')
  expect(invoke).toHaveBeenCalledWith('open_chat_link', { url: link.attributes('href') })
  expect(app.find('iframe').exists()).toBe(false)
})

test.each([
  {
    build: 'fresh install',
    configured: true,
    publicClient: true,
    directChat: true,
    clientId: 'publisher',
  },
  {
    build: 'existing personal registration',
    configured: true,
    publicClient: false,
    directChat: false,
    clientId: 'personal',
  },
  {
    build: 'guest-only build',
    configured: false,
    publicClient: false,
    directChat: true,
    clientId: null,
  },
])(
  'a $build keeps Kick setup out of Account and Guides',
  async ({ build: _build, ...registration }) => {
    initialKick = { ...initialKick, ...registration }
    const app = await openAccount()
    const setupCopy =
      /Kick connection on this PC|client secret|developer settings|receiver|webhooks|app owner/i
    await buttonNamed(app, 'Guides').trigger('click')
    expect(app.text()).not.toMatch(setupCopy)
    expect(app.find('input[type="password"], a[href*="/settings/developer"]').exists()).toBe(false)
    await buttonNamed(app, 'Close Guides').trigger('click')
    await buttonNamed(app, 'Kick accounts').trigger('click')
    const panel = app.get('.kick-account')
    expect(panel.text()).not.toMatch(setupCopy)
    expect(panel.find('input, form, details').exists()).toBe(false)
    if (registration.configured) {
      const viewer = { id: '7', login: 'kick-fern' }
      command.mockResolvedValueOnce({ ...initialKick, selected: viewer, saved: [viewer] })
      await buttonNamed(app, 'Copy sign-in link').trigger('click')
      await flushPromises()
      expect(invoke).toHaveBeenCalledWith('kick_sign_in', {
        onLinkReady: expect.any(Channel),
      })
      expect(panel.get('[aria-current="true"] strong').text()).toBe('@kick-fern')
    } else {
      expect(panel.text()).toContain('Kick sign-in is unavailable.')
    }
  },
)

test('Account shows both platforms when the viewer is signed out', async () => {
  const app = await openAccount()
  const identities = app.findAll('.account-identity')

  expect(identities.map((identity) => identity.get('strong').text())).toEqual([
    'Twitch account',
    'Kick account',
  ])
  expect(identities.map((identity) => identity.get('p').text())).toEqual([
    'Signed out',
    'Signed out',
  ])
})

test('Home opens first and the remembered viewer appears in Account', async () => {
  initialAccount = { kind: 'signed-in', viewer: outcomes.viewer }

  const app = mount(App)

  await flushPromises()

  expect(buttonNamed(app, 'Minimize').isVisible()).toBe(true)
  expect(app.get('main h1').text()).toBe('hi')
  await buttonNamed(app, 'Open Account').trigger('click')
  expect(app.get('main').text()).toContain('@riverfern')
  expect(app.get('.account-identity p').text()).toBe('Twitch')
})

test('both platforms support copy-link and Twitch offers phone sign-in', async () => {
  initialKick = { ...initialKick, configured: true, publicClient: true, directChat: true }
  const app = await openAccount()
  for (const platform of ['Kick', 'Twitch']) {
    await buttonNamed(app, platform + ' accounts').trigger('click')
    const panel = app.get('[role="dialog"] .account-panel')
    expect(panel.get('p').text()).toBe('No saved ' + platform + ' accounts.')
    expect(panel.text()).not.toContain('Open the copied link')
    const buttons = panel.findAll('.viewer-footer button').map((button) => button.text())
    expect(buttons).toEqual(
      platform === 'Kick' ? ['Copy sign-in link'] : ['Copy sign-in link', 'QR sign-in'],
    )
    expect(panel.find('details, input').exists()).toBe(false)
    await buttonNamed(app, 'Close ' + platform + ' accounts').trigger('click')
  }
})

test('switching, signing out and removing a Kick account preserves the Twitch viewer with the same ID', async () => {
  const first = { id: '7', login: 'kick-fern', avatarUrl: 'https://files.kick.com/fern.jpg' }
  const second = {
    id: outcomes.viewer.id,
    login: 'kick-river',
    avatarUrl: 'https://files.kick.com/river.jpg',
  }
  initialAccount = { kind: 'signed-in', viewer: outcomes.viewer }
  initialKick = {
    configured: true,
    publicClient: true,
    directChat: true,
    clientId: 'desktop-app',
    selected: first,
    saved: [first, second],
  }
  const app = await openAccount()
  await buttonNamed(app, 'Kick accounts').trigger('click')
  await flushPromises()
  const kickList = app.get('[aria-label="Saved Kick accounts"]')
  expect(app.find('.kick-account details').exists()).toBe(false)
  const names = () =>
    app
      .get('main')
      .findAll('.account-identity strong')
      .map((item) => item.text())
  expect(kickList.get('[aria-current="true"] strong').text()).toBe('@kick-fern')
  expect(kickList.findAll('.viewer-row img').map((avatar) => avatar.attributes('src'))).toEqual([
    first.avatarUrl,
    second.avatarUrl,
  ])

  command.mockResolvedValueOnce({ ...initialKick, selected: second })
  await buttonNamed(app, 'Switch to @kick-river').trigger('click')
  await flushPromises()
  expect(kickList.get('li:first-child[aria-current="true"] strong').text()).toBe('@kick-river')
  expect(names()).toEqual(['@riverfern', '@kick-river'])
  expect(app.findAll('.account-identity p').map((item) => item.text())).toEqual(['Twitch', 'Kick'])

  command.mockResolvedValueOnce({ ...initialKick, selected: null })
  await buttonNamed(app, 'Sign out @kick-river').trigger('click')
  await flushPromises()
  expect(kickList.find('[aria-current="true"]').exists()).toBe(false)
  expect(kickList.findAll('li')).toHaveLength(2)
  expect(names()).toEqual(['@riverfern', 'Kick account'])

  command.mockResolvedValueOnce({ ...initialKick, selected: null, saved: [first] })
  await buttonNamed(app, 'Remove @kick-river').trigger('click')
  await flushPromises()
  expect(kickList.findAll('li strong').map((row) => row.text())).toEqual(['@kick-fern'])
  expect(command.mock.calls.filter(([name]) => /^(select|remove)_/.test(name))).toEqual([
    ['select_kick_account', { viewerId: second.id, expectedViewerId: first.id }],
    ['select_kick_account', { viewerId: null, expectedViewerId: second.id }],
    ['remove_kick_account', { viewerId: second.id, expectedViewerId: null }],
  ])
  await buttonNamed(app, 'Close Kick accounts').trigger('click')
  await buttonNamed(app, 'Open Account').trigger('click')
  await buttonNamed(app, 'Twitch accounts').trigger('click')
  expect(app.get('[aria-label="Saved Twitch accounts"] [aria-current="true"] strong').text()).toBe(
    '@riverfern',
  )
})

test('a failed Kick browser sign-in can be retried from the same popup', async () => {
  initialKick = { ...initialKick, configured: true, publicClient: true, directChat: true }
  const app = await openAccount()
  await buttonNamed(app, 'Kick accounts').trigger('click')
  const dialog = app.get('[role="dialog"]')
  const viewer = { id: '7', login: 'kick-fern' }
  const consent = pending<typeof initialKick>()
  command.mockRejectedValueOnce('Kick declined sign-in.').mockReturnValueOnce(consent.promise)
  await buttonNamed(app, 'Copy sign-in link').trigger('click')
  await flushPromises()
  expect(dialog.get('[role="alert"]').text()).toBe('Kick declined sign-in.')
  const retry = buttonNamed(app, 'Copy sign-in link')
  retry.element.click()
  retry.element.click()
  await flushPromises()
  expect(dialog.get('[role="status"]').text()).toContain('Copying sign-in link…')
  expect(command.mock.calls.filter(([name]) => name === 'kick_sign_in')).toHaveLength(2)
  consent.resolve({ ...initialKick, selected: viewer, saved: [viewer] })
  await flushPromises()
  expect(dialog.get('li[aria-current="true"] strong').text()).toBe('@kick-fern')
  await buttonNamed(app, 'Close Kick accounts').trigger('click')
  expect(app.get('main h1').text()).toBe('hi')
})

test('adding a Kick account by clipboard preserves the current viewer after cancellation', async () => {
  const viewer = { id: '7', login: 'kick-fern' }
  initialKick = {
    ...initialKick,
    configured: true,
    publicClient: true,
    directChat: true,
    selected: viewer,
    saved: [viewer],
  }
  const app = await openAccount()
  await buttonNamed(app, 'Kick accounts').trigger('click')
  const dialog = app.get('[role="dialog"]')
  const consent = pending<typeof initialKick>()
  command.mockReturnValueOnce(consent.promise)
  await buttonNamed(app, 'Copy sign-in link').trigger('click')
  const [name, args] = command.mock.lastCall ?? []
  expect(name).toBe('kick_sign_in')
  expect(dialog.get('[role="status"]').text()).toBe('Copying sign-in link…')
  args.onLinkReady.onmessage(null)
  await flushPromises()
  expect(dialog.get('[role="status"]').text()).toMatch(/link copied.*paste.*browser.*this PC/i)
  expect(buttonNamed(app, 'Copy sign-in link').attributes('disabled')).toBeDefined()
  expect(buttonNamed(app, 'Sign out @kick-fern').attributes('disabled')).toBeDefined()
  await buttonNamed(app, 'Cancel').trigger('click')
  expect(invoke).toHaveBeenCalledWith('cancel_kick_sign_in')
  expect(buttonNamed(app, 'Cancel').attributes('disabled')).toBeDefined()
  consent.reject('Sign-in cancelled.')
  await flushPromises()
  args.onLinkReady.onmessage(null)
  await flushPromises()
  expect(dialog.get('li[aria-current="true"] strong').text()).toBe('@kick-fern')
  expect(dialog.find('[role="alert"], [role="status"]').exists()).toBe(false)
  expect(buttonNamed(app, 'Sign out @kick-fern').attributes('disabled')).toBeUndefined()
})

test('Statistics reads on demand, retries failed reads and refreshes without closing', async () => {
  const empty = {
    days: [{ date: '2026-11-29', count: 0 }],
    messagesByDay: {},
    favoriteEmotes: [],
    focusedTime: { byChannel: {}, earlierMs: 0 },
  }
  command.mockRejectedValueOnce(new Error('disk unavailable')).mockResolvedValueOnce(empty)
  const app = await openAccount()
  expect(command).not.toHaveBeenCalledWith('get_chat_statistics', undefined)
  await buttonNamed(app, 'Statistics').trigger('click')
  await flushPromises()
  expect(app.get('[role="alert"]').text()).toContain("Couldn't read statistics")
  await buttonNamed(app, 'Retry').trigger('click')
  await flushPromises()
  expect(app.text()).toContain('No emotes recorded yet.')
  expect(app.text()).toContain('No focused chat time recorded yet.')

  command.mockResolvedValueOnce({
    days: [{ date: '2026-11-29', count: 3 }],
    messagesByDay: { '2026-11-29': 3, '2024-02-29': 1 },
    focusedTime: {
      byChannel: {
        '51': { login: 'pond', ms: 850 },
        '72': { login: 'fern', ms: 5_400_000 },
        'kick:51': { login: 'pond', ms: 300_000 },
      },
      earlierMs: 60_000,
    },
    favoriteEmotes: [{ name: 'Okayeg', count: 2 }],
  })
  await buttonNamed(app, 'Refresh').trigger('click')
  await flushPromises()
  expect(app.findAll('tbody tr').map((row) => row.text())).toEqual([
    '#fern1 h 30 min',
    '#pond5 min',
    '#pondLess than 1 min',
    'Before per-chat tracking1 min',
    'Today3',
    'Okayeg2',
  ])

  const reads = () => command.mock.calls.filter(([name]) => name === 'get_chat_statistics').length
  const before = reads()
  await app.get('select').setValue('2024-02')
  expect(app.text()).toContain('1 message sent')
  command.mockResolvedValueOnce({
    ...empty,
    messagesByDay: { '2024-02-29': 2 },
  })
  expect(reads()).toBe(before)
  await buttonNamed(app, 'Refresh').trigger('click')
  await flushPromises()
  expect(app.get<HTMLSelectElement>('select').element.value).toBe('2024-02')
  expect(app.text()).toContain('2 messages sent')
})

test('a failed appearance save keeps the choice editable and a retry persists it', async () => {
  command.mockRejectedValueOnce(new Error('disk unavailable')).mockResolvedValueOnce(null)
  const app = await openAccount()

  await buttonNamed(app, 'Settings').trigger('click')
  const inline = app.get<HTMLInputElement>('input[value="inline"]')
  const history = app.get<HTMLInputElement>('input[type="checkbox"][aria-describedby]')
  const queueDelay = app.get<HTMLInputElement>('input[name="messageQueueDelayMs"]')
  expect(queueDelay.element.value).toBe('500')
  expect(history.element.checked).toBe(false)
  expect(app.get('a[href="https://recent-messages.robotty.de/privacy"]').text()).toBe(
    '(uses external API)',
  )
  await inline.setValue()
  await history.setValue(true)
  await app.get('input[name="fontSizePercent"]').setValue(125)
  await app.get('input[name="emoteSizePercent"]').setValue(150)
  await queueDelay.setValue(350)
  await app.get('[role="dialog"] form').trigger('submit')
  await flushPromises()

  expect(app.get('[role="alert"]').text()).toContain("Couldn't save")
  expect(inline.element.checked).toBe(true)
  expect(app.get('[aria-label="Message preview"] li').classes()).toContain('inline')
  await app.get('[role="dialog"] form').trigger('submit')
  await flushPromises()

  expect(command).toHaveBeenLastCalledWith('save_chat_appearance', {
    appearance: {
      layout: 'inline',
      showAvatars: true,
      moderatorBadgesOnly: false,
      repeatIntervalMs: 1500,
      messageQueueDelayMs: 350,
      fontSizePercent: 125,
      emoteSizePercent: 150,
      loadRecentChatHistory: true,
    },
  })
  expect(app.find('[role="dialog"]').exists()).toBe(false)
  await buttonNamed(app, 'Settings').trigger('click')
  expect(app.get<HTMLInputElement>('input[value="inline"]').element.checked).toBe(true)
  expect(
    app.get<HTMLInputElement>('input[type="checkbox"][aria-describedby]').element.checked,
  ).toBe(true)
  expect(app.get<HTMLInputElement>('input[name="messageQueueDelayMs"]').element.value).toBe('350')
})

test('a failed filter save preserves the typed term and the last saved toggle', async () => {
  const app = await openAccount()
  await buttonNamed(app, 'Message filters').trigger('click')
  const entry = app.get<HTMLInputElement>('#filter-entry')
  const builtIn = app.get<HTMLInputElement>('input[type="checkbox"]')
  await entry.setValue('Spoilers')
  command.mockRejectedValueOnce(new Error('disk unavailable'))
  await app.get('[role="dialog"] form').trigger('submit')
  await flushPromises()

  expect(entry.element.value).toBe('Spoilers')
  expect(app.get('[role="alert"]').text()).toContain("Couldn't save")
  expect(app.find('[aria-label="Blocked terms"]').exists()).toBe(false)
  await app.get('[role="dialog"] form').trigger('submit')
  await flushPromises()
  expect(app.get('[aria-label="Blocked terms"]').text()).toContain('Spoilers')

  command.mockRejectedValueOnce(new Error('disk unavailable'))
  await builtIn.setValue(true)
  await flushPromises()
  expect(builtIn.element.checked).toBe(false)
  expect(app.get('[role="alert"]').text()).toContain("Couldn't save")
})

test('an offline start keeps the account and updates the open dialog when Twitch responds', async () => {
  initialAccount = { kind: 'retrying', viewer: outcomes.viewer }

  const app = await openSignIn()
  const dialog = app.get('[role="dialog"]')

  expect(dialog.text()).toContain('@riverfern')
  expect(dialog.text()).toContain('try again automatically')
  expect(buttonNamed(app, 'QR sign-in').attributes('disabled')).toBeDefined()

  observer.onmessage({ kind: 'signed-in', viewer: outcomes.viewer })
  await flushPromises()

  expect(dialog.get('li[aria-current="true"]').text()).toContain('@riverfern')

  observer.onmessage({ kind: 'signed-out' })
  await flushPromises()

  expect(dialog.text()).not.toContain('@riverfern')
  expect(buttonNamed(app, 'QR sign-in').isVisible()).toBe(true)
})

test('removal returns to sign-in only after Windows clears the saved account', async () => {
  initialAccount = { kind: 'signed-in', viewer: outcomes.viewer }
  command
    .mockRejectedValueOnce("Couldn't remove the saved account.")
    .mockResolvedValueOnce({ kind: 'signed-out', generation: 1 })

  const app = await openSignIn()

  await buttonNamed(app, 'Remove @riverfern').trigger('click')
  await flushPromises()

  expect(app.get('[role="alert"]').text()).toMatch(/couldn't remove/i)
  expect(app.get('[role="dialog"]').text()).toContain('@riverfern')

  await buttonNamed(app, 'Remove @riverfern').trigger('click')
  await flushPromises()

  expect(command).toHaveBeenLastCalledWith('remove_account', { viewerId: outcomes.viewer.id })
  expect(buttonNamed(app, 'QR sign-in').isVisible()).toBe(true)
})

test('copying the link lets a viewer finish sign-in in their chosen browser', async () => {
  const signIn = pending<typeof signedIn>()

  command.mockReturnValueOnce(signIn.promise)

  const view = await openSignIn()

  await buttonNamed(view, 'Copy sign-in link').trigger('click')

  const args = command.mock.lastCall?.[1]

  if (!args || !('onLinkCopied' in args) || !(args.onLinkCopied instanceof Channel)) {
    throw new Error('Expected a notification channel for the clipboard action')
  }

  const { onLinkCopied } = args

  expect(invoke).toHaveBeenCalledWith('copy_sign_in_link', { onLinkCopied })
  expect(invoke).not.toHaveBeenCalledWith('sign_in')
  expect(view.get('[role="status"]').text()).not.toMatch(/link copied/i)

  onLinkCopied.onmessage(null)
  await flushPromises()

  expect(view.get('[role="status"]').text()).toMatch(/link copied.*paste.*browser.*this PC/i)
  expect(buttonNamed(view, 'Cancel').attributes('disabled')).toBeUndefined()

  signIn.resolve(signedIn)
  await flushPromises()
  onLinkCopied.onmessage(null)
  await flushPromises()

  expect(view.text()).toContain('@riverfern')
})

test('adding another account keeps the current viewer active during consent and after cancellation', async () => {
  initialAccount = signedIn
  const consent = pending<typeof signedIn>()
  command.mockReturnValueOnce(consent.promise).mockResolvedValueOnce(null)
  const view = await openSignIn()
  await buttonNamed(view, 'QR sign-in').trigger('click')
  expect(view.get('nav [aria-label="Open Account"]').attributes('data-tooltip')).toBe('Account')
  expect(buttonNamed(view, 'Sign out @riverfern').attributes('disabled')).toBeDefined()
  expect(buttonNamed(view, 'QR sign-in').attributes('disabled')).toBeDefined()
  expect(buttonNamed(view, 'Copy sign-in link').attributes('disabled')).toBeDefined()
  await buttonNamed(view, 'Cancel').trigger('click')
  consent.reject('Sign-in cancelled.')
  await flushPromises()
  expect(view.get('[role="dialog"]').text()).toContain('@riverfern')
  expect(buttonNamed(view, 'Sign out @riverfern').attributes('disabled')).toBeUndefined()
})

test('closing Account during browser consent returns to Home and lets the sign-in finish there', async () => {
  const signIn = pending<typeof signedIn>()
  const view = await openSignIn()

  command.mockReturnValueOnce(signIn.promise)
  await buttonNamed(view, 'QR sign-in').trigger('click')
  await buttonNamed(view, 'Close Twitch accounts').trigger('click')
  signIn.resolve(signedIn)
  await flushPromises()

  expect(view.get('main h1').text()).toBe('hi')
  expect(view.get('button[aria-label="Search chats"]').isVisible()).toBe(true)
  expect(invoke).not.toHaveBeenCalledWith('cancel_sign_in')
})

test('a clipboard failure leaves the copy action available for a new attempt', async () => {
  command.mockRejectedValueOnce("Couldn't copy the sign-in link.").mockResolvedValueOnce(signedIn)

  const view = await openSignIn()

  await buttonNamed(view, 'Copy sign-in link').trigger('click')
  await flushPromises()

  expect(view.get('[role="alert"]').text()).toBe("Couldn't copy the sign-in link.")

  await buttonNamed(view, 'Copy sign-in link').trigger('click')
  await flushPromises()

  expect(view.text()).toContain('@riverfern')
  expect(invoke).not.toHaveBeenCalledWith('sign_in')
})

test('signing in twice before the screen updates starts QR sign-in only once', async () => {
  const signIn = pending<typeof signedIn>()

  command.mockReturnValueOnce(signIn.promise)

  const view = await openSignIn()
  const button = buttonNamed(view, 'QR sign-in')

  button.element.click()
  button.element.click()

  expect(command.mock.calls).toEqual([
    ['twitch_device_sign_in', { onDeviceReady: expect.any(Channel) }],
  ])
  const { onDeviceReady } = command.mock.lastCall![1]
  onDeviceReady.onmessage({
    verificationUri: 'https://www.twitch.tv/activate?device-code=ABCDEFGH',
    userCode: 'ABCDEFGH',
  })
  await flushPromises()
  expect(view.get('img[alt="Twitch phone sign-in QR code"]').attributes('src')).toMatch(
    /^data:image\/gif;base64,/,
  )
  expect(view.get('[role="dialog"]').text()).toContain('ABCDEFGH')

  signIn.resolve(signedIn)
  await flushPromises()

  expect(view.text()).toContain('@riverfern')
})

test('a failed QR sign-in explains the problem and offers another attempt', async () => {
  command.mockRejectedValueOnce('This Twitch QR code expired.').mockResolvedValueOnce(signedIn)

  const view = await openSignIn()

  await buttonNamed(view, 'QR sign-in').trigger('click')
  await flushPromises()

  expect(view.get('[role="alert"]').text()).toBe('This Twitch QR code expired.')

  await buttonNamed(view, 'QR sign-in').trigger('click')
  await flushPromises()

  expect(command).toHaveBeenLastCalledWith('twitch_device_sign_in', {
    onDeviceReady: expect.any(Channel),
  })
  expect(view.text()).toContain('@riverfern')
})

test.each(['QR sign-in', 'Copy sign-in link'])(
  '%s allows cancellation and a fresh attempt',
  async (action) => {
    const signIn = pending<typeof signedIn>()

    command
      .mockReturnValueOnce(signIn.promise)
      .mockResolvedValueOnce(undefined)
      .mockResolvedValueOnce(signedIn)

    const view = await openSignIn()

    await buttonNamed(view, action).trigger('click')
    await buttonNamed(view, 'Cancel').trigger('click')

    expect(invoke).toHaveBeenCalledWith('cancel_sign_in')
    expect(buttonNamed(view, 'Cancel').attributes('disabled')).toBeDefined()

    signIn.reject('Sign-in cancelled.')
    await flushPromises()
    await buttonNamed(view, action).trigger('click')
    await flushPromises()

    expect(view.text()).toContain('@riverfern')
  },
)
