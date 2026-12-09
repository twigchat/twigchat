import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'
import { flushPromises, mount } from '@vue/test-utils'
import { expect, test } from 'vitest'
import App from '../App.vue'
import SidebarNav from './SidebarNav.vue'

const channel = {
  id: '42',
  membershipId: 'first-membership',
  login: 'river_pond',
  displayName: 'River_Pond',
  avatarUrl: 'https://static-cdn.jtvnw.net/river-pond.png',
}

test('the sidebar keeps stream badges, full viewer counts and unread state on the correct entry', async () => {
  const streams = new Map([
    [
      channel.id,
      {
        live: true,
        viewerCount: 12542,
        title: 'Pond life',
        gameName: 'Art',
      },
    ],
    [
      `kick:${channel.id}`,
      { live: true, viewerCount: 6, title: 'Evening sketches', gameName: 'Art' },
    ],
  ])
  const rail = mount(SidebarNav, {
    props: {
      preview: false,
      page: 'live',
      streams,
      activeMembershipId: channel.membershipId,
      joinedChannels: [
        channel,
        { ...channel, platform: 'kick', membershipId: 'second-membership' },
      ],
      unreadMemberships: new Set([channel.membershipId]),
    },
  })

  try {
    const entry = rail.get('button[aria-current="page"]')
    expect(entry.text()).toBe('LIVE12.5k')
    expect(entry.attributes('data-tooltip')).toBe('River_Pond\nPond life\nArt')
    expect(rail.get('[aria-label="Open river_pond Kick chat"]').attributes('data-tooltip')).toBe(
      'River_Pond\nEvening sketches\nArt',
    )
    expect(entry.attributes('aria-description')).toContain('12,542 viewers')
    expect(entry.attributes('aria-description')).toContain('Unread messages.')

    await rail.setProps({ streams: new Map([[channel.id, { live: false }]]) })
    expect(entry.text()).not.toContain('Offline')
    expect(entry.attributes('aria-description')).toContain('Offline')
    expect(entry.text()).not.toContain('viewers')
    expect(entry.attributes('data-tooltip')).not.toContain('Pond life')
    await rail.setProps({ streams: new Map() })
    expect(entry.text()).not.toContain('Offline')
    expect(entry.attributes('aria-description')).toBe('Unread messages.')
  } finally {
    rail.unmount()
  }
})

test('a saved profile image falls back to the channel initial until new artwork is available', async () => {
  const rail = mount(SidebarNav, {
    props: {
      page: 'live',
      preview: false,
      joinedChannels: [channel],
      activeMembershipId: channel.membershipId,
    },
  })

  try {
    const entry = rail.get('button[aria-current="page"]')

    expect(entry.get('img').attributes('src')).toBe(channel.avatarUrl)
    expect(entry.get('.avatar').classes()).not.toContain('initial')
    await entry.get('img').trigger('error')
    expect(entry.find('img').exists()).toBe(false)
    expect(entry.text()).toBe('R')
    expect(entry.get('.avatar').classes()).toContain('initial')

    const updated = { ...channel, avatarUrl: 'https://static-cdn.jtvnw.net/new-pond.png' }

    await rail.setProps({ joinedChannels: [updated] })
    expect(entry.get('img').attributes('src')).toBe(updated.avatarUrl)
    expect(entry.get('.avatar').classes()).not.toContain('initial')
  } finally {
    rail.unmount()
  }
})

test('a saved channel can be opened or left by mouse or keyboard while signed out', async () => {
  const rail = mount(SidebarNav, {
    attachTo: document.body,
    props: { page: 'home', preview: false, joinedChannels: [channel] },
  })

  try {
    const entry = rail.get('button[aria-label="Open river_pond chat"]')

    await entry.trigger('click')
    expect(rail.emitted('open-joined')).toEqual([[channel]])

    await entry.trigger('contextmenu')
    const menu = rail.get('[role="menu"]')
    expect(document.activeElement).toBe(menu.element)

    expect(menu.findAll('[role="menuitem"]').map((item) => item.text())).toEqual([
      'Open live',
      'Leave chat',
      'Manage stream links…',
    ])

    await menu.trigger('keydown', { key: 'Escape' })
    await flushPromises()
    expect(document.activeElement).toBe(entry.element)

    await entry.trigger('keydown', { key: 'F10', shiftKey: true })
    await rail.get('[role="menu"]').trigger('keydown', { key: 'End' })
    expect(document.activeElement?.getAttribute('role')).toBe('menuitemcheckbox')
    expect(document.activeElement?.textContent).toBe('Local slow mode')
    await rail.get('[role="menu"]').trigger('keydown', { key: 'Home' })
    await rail.get('[role="menu"]').trigger('keydown', { key: 'ArrowDown' })
    expect(document.activeElement?.textContent).toBe('Leave chat')

    await rail.get('[role="menu"] .leave-channel').trigger('click')
    expect(rail.emitted('leave')).toEqual([[channel]])
  } finally {
    rail.unmount()
  }
})

test('rejoining the same broadcaster does not select its new sidebar entry', async () => {
  const rail = mount(SidebarNav, {
    props: {
      page: 'live',
      preview: false,
      joinedChannels: [channel],
      activeMembershipId: channel.membershipId,
    },
  })

  try {
    const entry = 'button[aria-label="Open river_pond chat"]'

    expect(rail.get(entry).attributes('aria-current')).toBe('page')
    await rail.setProps({ joinedChannels: [{ ...channel, membershipId: 'next-membership' }] })
    expect(rail.get(entry).attributes('aria-current')).toBeUndefined()
  } finally {
    rail.unmount()
  }
})

test('only the membership that opened a stream can close it when both platforms use the same login', async () => {
  const kick = { ...channel, platform: 'kick' as const, membershipId: 'kick-membership' }
  const rail = mount(SidebarNav, {
    props: {
      preview: false,
      page: 'home',
      joinedChannels: [channel, kick],
      playingChannelKey: kick.membershipId,
    },
  })

  try {
    const [twitchEntry, kickEntry] = rail.findAll('button[aria-haspopup="menu"]')
    await twitchEntry.trigger('contextmenu')
    expect(twitchEntry.attributes('aria-expanded')).toBe('true')
    expect(kickEntry.attributes('aria-expanded')).toBe('false')
    expect(rail.get('[role="menu"]').text()).not.toContain('Close stream')
    await kickEntry.trigger('contextmenu')
    expect(rail.get('[role="menu"]').text()).toContain('Close stream')
  } finally {
    rail.unmount()
  }
})

test('Search chats opens a channel preview and its notepad without opening the account flow', async () => {
  mockIPC(() => null)

  const app = mount(App, { attachTo: document.body })

  try {
    await flushPromises()

    expect(app.get('main h1').text()).toBe('hi')
    expect(app.find('button[aria-label="Open Account"]').exists()).toBe(true)
    expect(
      app.get('nav [aria-label="Open pondside Kick preview"]').attributes('data-tooltip'),
    ).toBe('pondside\nArt')

    expect(app.find('main input').exists()).toBe(false)
    await app.get('button[aria-label="Search chats"]').trigger('click')
    await app.get('input[type="search"]').setValue('snail')
    await app
      .get('[aria-label="Search chats"][role="dialog"] button[aria-label="Open snailpace preview"]')
      .trigger('click')

    expect(app.get('main').attributes('aria-label')).toBe('#snailpace')
    expect(app.get('button[aria-label="Send message"]').attributes('disabled')).toBeDefined()

    await app.get('button[aria-label="Open notepad"]').trigger('click')

    expect(app.get('[role="dialog"]').text()).toContain('Notepad')

    await app.get('button[data-tooltip="Insert !hello into draft"]').trigger('click')

    expect(app.get('textarea').element.value).toBe('Hey chat!')

    await app.get('button[aria-label="Open Home"]').trigger('click')

    expect(app.get('main h1').text()).toBe('hi')

    await app.get('nav button[aria-label="Open okayeg preview"]').trigger('click')

    expect(app.get('textarea').element.value).toBe('')

    await app.get('nav button[aria-label="Open snailpace preview"]').trigger('click')

    expect(app.get('textarea').element.value).toBe('Hey chat!')
  } finally {
    app.unmount()
    clearMocks()
  }
})

test('a popup blocks only the content and releases focus on Escape, backdrop or navigation', async () => {
  mockIPC(() => null)

  const app = mount(App, { attachTo: document.body })

  try {
    await app.get('nav button[aria-label="Open okayeg preview"]').trigger('click')

    const notepad = app.get<HTMLButtonElement>('button[aria-label="Open notepad"]')
    const home = app.get<HTMLButtonElement>('button[aria-label="Open Home"]')

    notepad.element.focus()
    await notepad.trigger('click')
    await flushPromises()

    const close = app.get('button[aria-label="Close Notepad"]')

    expect(document.activeElement).toBe(close.element)
    expect(notepad.element.closest('[inert]')).toBeTruthy()
    expect(home.element.closest('[inert]')).toBeNull()
    expect(app.get('button[aria-label="Minimize"]').element.closest('[inert]')).toBeNull()

    await close.trigger('keydown', { key: 'Escape' })
    await flushPromises()

    expect(app.find('[role="dialog"]').exists()).toBe(false)
    expect(document.activeElement).toBe(notepad.element)

    await notepad.trigger('click')
    await app.get('[role="dialog"]').element.parentElement!.click()
    await flushPromises()

    expect(app.find('[role="dialog"]').exists()).toBe(false)

    await notepad.trigger('click')
    home.element.focus()
    await home.trigger('click')
    await flushPromises()

    expect(app.find('[role="dialog"]').exists()).toBe(false)
    expect(app.get('main').element.closest('[inert]')).toBeNull()
    expect(document.activeElement).toBe(home.element)
  } finally {
    app.unmount()
    clearMocks()
  }
})

test('sample channel menu marks a preview read and lets the viewer leave and rejoin', async () => {
  mockIPC(() => null)

  const app = mount(App, { attachTo: document.body })
  const channel = 'button[aria-label="Open snailpace preview"]'

  try {
    const railEntry = app.get(`nav ${channel}`)

    expect(railEntry.text()).toContain('LIVE')
    expect(railEntry.attributes('aria-description')).toContain('Unread')

    await railEntry.trigger('contextmenu')
    const menu = app.get('[role="menu"]')
    const disabled = menu.findAll('button:disabled').map((button) => button.text())

    expect(disabled).toEqual([
      'Keep connection',
      'Mention sounds',
      'Go-live notifications',
      'Category change notifications',
      'Local slow mode',
    ])
    expect(document.activeElement).toBe(menu.element)
    await menu.trigger('keydown', { key: 'ArrowUp' })
    expect(document.activeElement?.textContent).toBe('Mark as read')
    await menu.trigger('keydown', { key: 'ArrowDown' })
    expect(document.activeElement?.textContent).toBe('Open live')
    await menu.trigger('keydown', { key: 'ArrowDown' })

    expect(document.activeElement?.textContent).toBe('Leave preview')
    await menu.trigger('keydown', { key: 'ArrowDown' })

    expect(document.activeElement?.textContent).toBe('Mark as read')
    await menu.findAll('button:enabled')[2].trigger('click')

    expect(railEntry.attributes('aria-description')).not.toContain('Unread')

    await railEntry.trigger('keydown', { key: 'F10', shiftKey: true })
    await app.get('[role="menu"] .leave-channel').trigger('click')

    expect(app.find(`nav ${channel}`).exists()).toBe(false)

    await app.get('button[aria-label="Search chats"]').trigger('click')
    await app.get(`[aria-label="Search chats"][role="dialog"] ${channel}`).trigger('click')

    expect(app.get(`nav ${channel}`).attributes('aria-current')).toBe('page')
  } finally {
    app.unmount()
    clearMocks()
  }
})
