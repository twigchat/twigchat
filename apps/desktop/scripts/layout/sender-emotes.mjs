import assert from 'node:assert/strict'
import { room, timeline } from './timeline.mjs'

export function presenceFixture() {
  window.presenceReplay = {
    calls: [],
    watches: [],
    listeners: 0,
    watch({ rooms, onEvent }) {
      this.watches.push(rooms)
      if (onEvent) {
        this.listeners++
        this.events = onEvent
      }
    },
    post(channel, senderId, id) {
      const text = '4House Personal'
      window.chatReplay.publish(channel, {
        kind: 'message',
        id,
        senderId,
        senderName: senderId,
        text,
        timestamp: '2026-11-30T12:00:00Z',
        fragments: [{ kind: 'text', text }],
      })
    },
  }
}

export async function verifySenderEmotes(page) {
  await page.route('**/replay/*.svg', (route) =>
    route.fulfill({
      contentType: 'image/svg+xml',
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"/>',
    }),
  )
  await page.waitForFunction(() => window.presenceReplay.watches.at(-1)?.length === 2)
  await page.evaluate(() => window.chatReplay.signOut())
  await room(page, 'pond').click()
  const before = await page.evaluate(() => window.presenceReplay.calls.slice())
  await page.evaluate(() => {
    const { events } = window.presenceReplay
    for (let n = 0; n < 1000; n++) window.presenceReplay.post('pond', String(1000 + n), String(n))
    const art = { id: 'personal', src: '/replay/personal.svg', width: 32, height: 32 }
    events.onmessage({ kind: 'set', setId: 'set', emotes: { '4House': art, Personal: art } })
    const senders = [{ platform: 'twitch', id: '3' }]
    events.onmessage({ kind: 'grant', setId: 'set', senders, active: true })
    window.presenceReplay.post('pond', '3', 'entitled')
    window.presenceReplay.post('pond', '4', 'ordinary')
    window.presenceReplay.post('fern', '3', 'other-room')
    events.onmessage({ kind: 'grant', setId: 'set', senders, active: false })
    window.presenceReplay.post('pond', '3', 'revoked')
  })
  const body = (id) => timeline(page).locator(`[data-message-id="${id}"] p`)
  for (const id of ['ordinary', 'revoked']) {
    assert.equal(
      await body(id).getByRole('img', { name: '4House' }).getAttribute('src'),
      '/replay/pond-house.svg',
    )
    assert.match(await body(id).innerText(), /Personal/)
  }
  assert.equal(
    await body('entitled').getByRole('img', { name: '4House' }).getAttribute('src'),
    '/replay/personal.svg',
  )
  await room(page, 'fern').click()
  assert.equal(
    await body('other-room').getByRole('img', { name: 'Personal' }).getAttribute('src'),
    '/replay/personal.svg',
  )
  assert.equal(await page.evaluate(() => window.presenceReplay.listeners), 1)
  assert.deepEqual(await page.evaluate(() => window.presenceReplay.calls), before)
}
