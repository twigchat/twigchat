import assert from 'node:assert/strict'
import { layout, room } from './timeline.mjs'

export function rankingFixture() {
  const artwork = (id) => ({ id, src: '/replay/' + id + '.svg', width: 28, height: 28 })
  const saved = () => JSON.parse(localStorage.getItem('ranking-replay') ?? '{}')
  let sequence = 0

  window.rankingReplay = {
    rooms: {
      72: {
        Keepo: artwork(sessionStorage.getItem('fern-keepo') ?? 'fern-keepo'),
        Kappa: artwork('fern-kappa'),
      },
    },
    async read() {
      const counts = saved()

      // On relaunch, deliver the saved rankings after the other desktop fixtures are ready.
      if (sessionStorage.getItem('fern-keepo'))
        await new Promise((resolve) => setTimeout(resolve, 500))

      return counts
    },
    record(emoteNames) {
      const counts = saved()
      for (const name of emoteNames) counts[name] = (counts[name] ?? 0) + 1
      localStorage.setItem('ranking-replay', JSON.stringify(counts))

      return Object.fromEntries(emoteNames.map(name => [name, counts[name]]))
    },
    async send({ text, emoteNames = [] }) {
      if (window.rejectSend) return { kind: 'rejected', reason: 'Rejected in replay' }
      if (window.lateDelivery) {
        await window.lateDelivery
        return { kind: 'delivered-after-close', id: 'sent-' + ++sequence, emoteUsage: this.record(emoteNames) }
      }

      return {
        kind: 'accepted',
        id: 'sent-' + ++sequence,
        senderId: '1',
        senderName: 'viewer',
        text,
        emoteUsage: this.record(emoteNames),
      }
    },
  }
  window.viewerEmoteLookup = ({ viewerId }) =>
    (viewerId === '1' ? ['Karma', 'Kappa'] : []).map((text) => ({
      kind: 'emote',
      text,
      ...artwork('twitch-' + text),
    }))
}

export async function verifyPendingEmoteSend(page) {
  await page.addInitScript(() => {
    window.firstPondLookup = new Promise(resolve => { window.finishPond = resolve })
  })
  await page.reload()
  await room(page, 'pond').waitFor()
  await page.evaluate(() => {
    const lookup = window.viewerEmoteLookup
    const pause = new Promise(resolve => { window.finishTwitch = resolve })
    window.viewerEmoteLookup = async (...args) => {
      await pause
      return lookup(...args)
    }
    window.chatReplay.signIn({ id: '1', login: 'viewer', canReadEmotes: true })
  })
  await room(page, 'pond').click()
  const draft = page.getByRole('textbox', { name: 'Message draft' })
  const send = page.getByRole('button', { name: 'Send message' })
  await draft.fill('Keepo Keepo Karma Karma Karma')
  await send.click()
  await page.waitForFunction(() => document.querySelector('[aria-label="Message draft"]').textContent === '')
  await page.evaluate(() => { window.finishPond(); window.finishTwitch() })
  await layout(page)
  await draft.fill('k')
  await draft.press('Tab')
  assert.equal(await draft.locator('[data-draft-emote]').getAttribute('data-draft-emote'), 'Karma')

  await page.evaluate(() => {
    window.lateDelivery = new Promise(resolve => { window.releaseDelivery = resolve })
  })
  await draft.fill('Kappa Kappa Kappa')
  await send.click()
  assert.equal(await draft.textContent(), '')
  await page.evaluate(() => {
    window.chatReplay.signIn({ id: '2', login: 'next', canReadEmotes: true })
    window.releaseDelivery()
  })
  await layout(page)
  assert.equal(await draft.textContent(), 'Kappa Kappa Kappa')
  await draft.fill('k')
  await draft.press('Tab')
  assert.equal(await draft.locator('[data-draft-emote]').getAttribute('data-draft-emote'), 'Kappa')
}

export async function verifyEmoteRanking(page) {
  await page.route('**/replay/*.svg', (route) =>
    route.fulfill({
      contentType: 'image/svg+xml',
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="28" height="28"/>',
    }),
  )
  const draft = page.getByRole('textbox', { name: 'Message draft' })
  const strip = page.getByRole('listbox', { name: 'Emote suggestions' })
  const signIn = (id) =>
    page.evaluate(
      (id) => window.chatReplay.signIn({ id, login: 'viewer' + id, canReadEmotes: true }),
      id,
    )
  async function order(names, firstSrc) {
    await draft.fill('k')
    await draft.press('Tab')
    await strip.waitFor()
    assert.deepEqual(
      await strip
        .getByRole('option')
        .evaluateAll((options) => options.map((o) => o.getAttribute('aria-label'))),
      names,
    )
    const first = draft.getByRole('img', { name: names[0], exact: true })
    await first.waitFor()
    if (firstSrc) assert.equal(await first.getAttribute('src'), firstSrc)
  }
  async function send(text) {
    await draft.fill(text)
    await page.getByRole('button', { name: 'Send message' }).click()
  }
  await signIn('1')
  await room(page, 'pond').click()
  await order(['Kappa', 'Keepo', 'Koi', 'Karma'], '/replay/Kappa.svg')
  await draft.press('Tab')
  await draft.press('Tab')
  await order(['Kappa', 'Keepo', 'Koi', 'Karma'])

  const repeated = 'Keepo Keepo Kappa keepo Keepo!'
  await send(repeated)
  await page.evaluate((text) => {
    const deliver = (id, senderId, text) =>
      window.chatReplay.publish('pond', {
        kind: 'message',
        id,
        senderId,
        senderName: senderId,
        text,
        timestamp: new Date().toISOString(),
      })
    deliver('sent-1', '1', text)
    deliver('another-chatter', '2', 'Kappa Kappa Kappa')
  }, repeated)
  await order(['Keepo', 'Kappa', 'Koi', 'Karma'])
  await send('Kappa')
  await order(['Kappa', 'Keepo', 'Koi', 'Karma'])
  await page.evaluate(() => {
    window.rejectSend = true
  })
  await send('Keepo')
  await order(['Kappa', 'Keepo', 'Koi', 'Karma'])
  await page.evaluate(() => {
    window.rejectSend = false
  })
  await send('Karma Karma Karma Keepo')
  await order(['Keepo', 'Karma', 'Kappa', 'Koi'])
  await send('Karma')
  await order(['Karma', 'Keepo', 'Kappa', 'Koi'])

  await room(page, 'fern').click()
  await order(['Karma', 'Keepo', 'Kappa'])
  await signIn('2')
  await order(['Keepo', 'Kappa'], '/replay/fern-keepo.svg')

  await page.evaluate(() => sessionStorage.setItem('fern-keepo', 'new-art'))
  await page.reload()
  await room(page, 'fern').click()
  await order(['Keepo', 'Kappa'], '/replay/new-art.svg')
  await signIn('1')
  await room(page, 'pond').click()
  await order(['Karma', 'Keepo', 'Kappa', 'Koi'])
}
