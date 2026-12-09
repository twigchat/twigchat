import assert from 'node:assert/strict'
import { room } from './timeline.mjs'
import { copyDraft } from './draft-clipboard.mjs'

export function viewerEmoteFixture() {
  window.viewerEmoteLookup = async ({ viewerId, broadcasterId }, catalogue) => {
    if (viewerId === '1' && broadcasterId === '72' && window.delayFernEmotes) {
      await new Promise((resolve) => {
        window.finishOldLookup = resolve
      })
    }
    return catalogue.filter(
      (emote) =>
        emote.text === 'TwitchGlobal' ||
        (viewerId === '1' && (emote.text === 'BirchSub' || broadcasterId === '51')),
    )
  }
}

export async function verifyViewerEmotes(page) {
  await page.route(/^https:\/\/static-cdn\.jtvnw\.net\/emoticons\/v2\//, (route) =>
    route.fulfill({
      contentType: 'image/svg+xml',
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="28" height="28"/>',
    }),
  )
  await room(page, 'pond').click()
  const draft = page.getByRole('textbox', { name: 'Message draft' })
  async function unmatched(prefix) {
    await draft.fill(prefix)
    await draft.press('Tab')
    assert.ok(await draft.evaluate((field) => field === document.activeElement))
  }

  await unmatched('Bir')
  assert.deepEqual(await page.evaluate(() => window.chatReplay.viewerEmoteReads), [])
  await page.getByRole('button', { name: 'Open Account' }).click()
  await page.getByRole('button', { name: 'Twitch accounts', exact: true }).click()
  await page.getByRole('button', { name: 'Remove @viewer', exact: true }).click()
  await page.getByRole('button', { name: 'Close Twitch accounts' }).click()
  await page.getByRole('button', { name: 'Open Account' }).click()
  await page.getByRole('button', { name: 'Twitch accounts', exact: true }).click()
  await page.getByRole('button', { name: 'QR sign-in' }).click()
  await page.getByRole('button', { name: /^Sign out @/ }).waitFor()
  await page.getByRole('button', { name: 'Close Twitch accounts' }).click()
  await room(page, 'pond').click()
  await page.waitForFunction(() => window.chatReplay.viewerEmoteReads.length === 1)
  await draft.fill('Alder')
  await draft.press('Tab')
  await draft.getByRole('img', { name: 'AlderHi' }).waitFor()
  await page.evaluate(() =>
    window.chatReplay.publish('pond', {
      kind: 'message',
      id: 'other-sub',
      senderId: '9',
      senderName: 'Other',
      timestamp: new Date().toISOString(),
      text: 'OtherSub',
      fragments: [
        {
          kind: 'emote',
          text: 'OtherSub',
          src: 'https://static-cdn.jtvnw.net/emoticons/v2/999/static/dark/1.0',
        },
      ],
    }),
  )
  const received = page.getByRole('img', { name: 'OtherSub', exact: true })
  await received.waitFor()
  await unmatched('OtherSub')

  await room(page, 'fern').click()
  await unmatched('Alder')
  await draft.fill('Bir')
  await draft.press('Tab')
  await draft.getByRole('img', { name: 'BirchSub' }).waitFor()
  await room(page, 'pond').click()
  assert.equal(await page.evaluate(() => window.chatReplay.viewerEmoteReads.length), 2)

  await draft.fill('go Bir TwitchGlobal')
  await draft.press('Home')
  for (let i = 0; i < 6; i++) await draft.press('ArrowRight')
  await draft.press('Tab')
  await draft.getByRole('img', { name: 'BirchSub' }).waitFor()
  assert.equal(await draft.getByRole('img').count(), 1)
  await draft.press('ArrowRight')
  await page.evaluate(() => window.chatReplay.signOut())
  await draft.getByRole('img').waitFor({ state: 'hidden' })
  await page.keyboard.type('! ')
  assert.equal(await copyDraft(draft), 'go BirchSub ! TwitchGlobal')

  await page.evaluate(() =>
    window.chatReplay.signIn({ id: '1', login: 'viewer', canReadEmotes: true }),
  )
  await draft.getByRole('img', { name: 'BirchSub' }).waitFor()
  assert.equal(await draft.getByRole('img').count(), 1)
  await page.evaluate(() => {
    window.delayFernEmotes = true
  })
  await room(page, 'fern').click()
  await page.waitForFunction(() => !!window.finishOldLookup)
  await page.evaluate(() =>
    window.chatReplay.signIn({ id: '2', login: 'next', canReadEmotes: true }),
  )
  await page.waitForFunction(() =>
    window.chatReplay.viewerEmoteReads.some((read) => read.viewerId === '2'),
  )
  await page.evaluate(() => window.finishOldLookup())
  await unmatched('Bir')
  await unmatched('Alder')
  await draft.fill('TwitchG')
  await draft.press('Tab')
  await draft.getByRole('img', { name: 'TwitchGlobal' }).waitFor()
  await page.evaluate(() => {
    const { generation } = window.chatReplay.viewerEmoteReads.at(-1)
    window.chatReplay.signIn({ id: '2', login: 'next' }, generation)
  })
  await draft.getByRole('img').waitFor({ state: 'hidden' })
  await unmatched('TwitchG')
  await draft.fill('4Ho')
  await draft.press('Tab')
  assert.equal(await draft.locator('[data-draft-emote]').getAttribute('data-draft-emote'), '4House')
  await room(page, 'pond').click()
  assert.equal(await draft.getByRole('img').count(), 0)
  assert.equal(await copyDraft(draft), 'go BirchSub ! TwitchGlobal')
  await received.waitFor()
  await draft.press('Home')
  await draft.press('ArrowRight')
  await page.getByRole('button', { name: 'Open Account' }).click()
  await room(page, 'pond').click()
  await draft.focus()
  await page.keyboard.type('?')
  assert.equal(await copyDraft(draft), 'g?o BirchSub ! TwitchGlobal')

  await draft.press('Home')
  for (let n = 0; n < 8; n++) await draft.press('ArrowRight')
  await page.keyboard.press('Backspace')
  await page.keyboard.type('X')
  assert.equal(await copyDraft(draft), 'g?o BirXhSub ! TwitchGlobal')

  await draft.press('Home')
  await draft.press('ArrowRight')
  await page.evaluate(() => window.chatReplay.publish('pond', { kind: 'banned' }))
  await page.getByText("You are banned from this channel's chat.").waitFor()
  await page.evaluate(() => window.chatReplay.signOut())
  await draft.focus()
  await page.keyboard.type('!')
  assert.equal(await copyDraft(draft), 'g!?o BirXhSub ! TwitchGlobal')

  const scopedViewer = { id: '1', login: 'viewer', canReadEmotes: true }
  await page.evaluate((viewer) => window.chatReplay.signIn(viewer), scopedViewer)
  await draft.fill('Bir')
  await draft.press('Tab')
  await draft.getByRole('img', { name: 'BirchSub' }).waitFor()
  await page.evaluate(() => window.chatReplay.signOut())
  await draft.getByRole('img').waitFor({ state: 'hidden' })
  await draft.press('Home')
  await draft.press('ArrowRight')
  await page.evaluate((viewer) => window.chatReplay.signIn(viewer), scopedViewer)
  await page.keyboard.type('X')
  assert.equal(await copyDraft(draft), 'BXirchSub')
}
