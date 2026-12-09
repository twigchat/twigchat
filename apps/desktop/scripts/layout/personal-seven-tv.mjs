import assert from 'node:assert/strict'
import { copyDraft } from './draft-clipboard.mjs'
import { room, timeline } from './timeline.mjs'

export function personalSetFixture() {
  window.personalReads = []
  window.personalSevenTvLookup = async (id) => {
    window.personalReads.push(id)
    const art = { id, src: '/replay/personal-' + id + '.svg', width: 32, height: 32 }

    if (id === '2') {
      await new Promise((resolve) => {
        window.finishPersonal = resolve
      })
      return { LateAlias: art }
    }

    return { MyAlias: art, '4House': art }
  }
}

export async function verifyPersonalSevenTv(page) {
  await page.route('**/replay/*.svg', (route) =>
    route.fulfill({
      contentType: 'image/svg+xml',
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"/>',
    }),
  )
  const draft = page.getByRole('textbox', { name: 'Message draft' })
  const picker = page.getByRole('button', { name: 'Open emotes' })
  const sevenTv = page.getByRole('region', { name: '7TV', exact: true })
  await room(page, 'pond').click()
  await picker.click()
  const duplicate = sevenTv.getByRole('button', { name: '4House', exact: true })
  assert.equal(await duplicate.getByRole('img').getAttribute('src'), '/replay/personal-1.svg')
  await sevenTv.getByRole('button', { name: 'MyAlias' }).click()
  assert.equal(await copyDraft(draft), 'MyAlias')

  await page.evaluate(() => {
    const text = 'MyAlias 4House'
    window.chatReplay.publish('pond', {
      kind: 'message',
      id: 'from-river',
      senderId: '3',
      senderName: 'River',
      timestamp: '2026-11-30T12:00:00Z',
      text,
      fragments: [{ kind: 'text', text }],
    })
  })
  const message = timeline(page).locator('[data-message-id="from-river"]')
  const channelImage = message.getByRole('img', { name: '4House', exact: true })
  assert.equal(await channelImage.getAttribute('src'), '/replay/pond-house.svg')
  assert.match(await message.innerText(), /MyAlias/)
  assert.equal(await message.getByRole('img', { name: 'MyAlias', exact: true }).count(), 0)

  await room(page, 'fern').click()
  await draft.fill('MyAl')
  await draft.press('Tab')
  await draft.getByRole('img', { name: 'MyAlias' }).waitFor()
  await page.getByRole('button', { name: 'Send message' }).click()
  assert.equal(await page.evaluate(() => window.chatReplay.sends.at(-1).text), 'MyAlias')
  const sent = timeline(page).locator('[data-message-id="sent-1"]')
  const sentArt = sent.getByRole('img', { name: 'MyAlias', exact: true })
  assert.equal(await sentArt.getAttribute('src'), '/replay/personal-1.svg')
  assert.deepEqual(await page.evaluate(() => window.personalReads), ['1'])

  await room(page, 'pond').click()
  await page.evaluate(() => window.chatReplay.signIn({ id: '2', login: 'brook' }))
  await page.waitForFunction(() => !!window.finishPersonal)
  await draft.getByRole('img', { name: 'MyAlias' }).waitFor({ state: 'detached' })
  assert.equal(await copyDraft(draft), 'MyAlias')
  await page.evaluate(() => window.chatReplay.signOut())
  await page.evaluate(() => window.finishPersonal())
  await page.evaluate(() =>
    window.chatReplay.publish('fern', {
      kind: 'message',
      id: 'sent-1',
      senderId: '1',
      senderName: 'Viewer',
      highlight: 'first-message',
      timestamp: '2026-11-30T12:01:00Z',
      text: 'MyAlias',
      fragments: [{ kind: 'text', text: 'MyAlias' }],
    }),
  )
  await room(page, 'fern').click()
  assert.equal(await sent.count(), 1)
  assert.equal(await sent.getAttribute('aria-description'), 'First message in this channel')
  assert.equal(await sentArt.getAttribute('src'), '/replay/personal-1.svg')
  await room(page, 'pond').click()
  await picker.click()
  assert.equal(await sevenTv.getByRole('button', { name: 'LateAlias' }).count(), 0)
  assert.equal(await sevenTv.getByRole('button', { name: 'MyAlias' }).count(), 0)
  await sevenTv.getByRole('button', { name: '4House', exact: true }).waitFor()
  assert.deepEqual(await page.evaluate(() => window.personalReads), ['1', '2'])
}
