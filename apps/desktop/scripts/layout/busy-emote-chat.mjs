import assert from 'node:assert/strict'
import { copyDraft } from './draft-clipboard.mjs'
import { fileURLToPath } from 'node:url'
import {
  assertBottom,
  assertPixels,
  assertPlace,
  assertUnread,
  firstVisibleRow,
  layout,
  messages,
  placeRow,
  room,
  timeline,
} from './timeline.mjs'

const animation = fileURLToPath(
  new URL('../../tests/fixtures/animated-reaction.gif', import.meta.url),
)
const originalText = 'hey  Kappa 😄'

async function populateChats(page) {
  await page.evaluate((copyText) => {
    for (const login of ['pond', 'fern']) {
      for (let i = 0; i < 300; i++) {
        let text = 'Wave  Hat Wave'
        let fragments

        if (login === 'fern' && i === 140) text = 'Hat before Wave  Hat Wave'
        if (login === 'pond' && i === 149) text = Array(12).fill('Wide').join(' ')
        if (login === 'pond' && i === 75) {
          text = 'Rare'
          fragments = [{ kind: 'emote', text, src: '/replay/rare.gif', width: 70, height: 28 }]
        }
        if (login === 'fern' && i === 299) {
          // Twitch spans can arrive without dimensions. The decoded width changes the wrap.
          fragments = Array.from({ length: 14 }, () => [
            { kind: 'emote', text: 'X', src: '/replay/late.gif' },
            { kind: 'text', text: ' ' },
          ]).flat()
          text = fragments.map((part) => part.text).join('')
        }
        if (login === 'pond' && i === 151) {
          text = copyText
          fragments = [
            { kind: 'text', text: 'hey  ' },
            { kind: 'emote', text: 'Kappa', src: '/replay/wave.gif' },
            { kind: 'text', text: ' 😄' },
          ]
        }
        window.chatReplay.publish(login, {
          kind: 'message',
          id: `${login}-${i}`,
          senderId: '1',
          senderName: 'River',
          timestamp: '2026-11-29T10:00:00Z',
          text,
          fragments: fragments ?? [{ kind: 'text', text }],
        })
      }
    }
  }, originalText)
}

export async function verifyBusyEmoteChat(page) {
  const failure = Promise.withResolvers()
  const lateImage = Promise.withResolvers()
  const gifRequests = new Set()
  await page.route('https://cdn.7tv.app/emote/wide/*', async (route) => {
    await failure.promise
    await route.abort()
  })
  await page.route('**/replay/*.gif', async (route) => {
    const path = new URL(route.request().url()).pathname
    gifRequests.add(path)

    if (path === '/replay/late.gif') await lateImage.promise
    await route.fulfill({ path: animation, contentType: 'image/gif' })
  })
  await page.route('**/replay/hat.svg', (route) =>
    route.fulfill({
      contentType: 'image/svg+xml',
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"/>',
    }),
  )

  try {
    await populateChats(page)
    const draft = page.getByRole('textbox', { name: 'Message draft' })
    const chat = timeline(page)
    await assertUnread(page, 'pond', true)
    await assertUnread(page, 'fern', true)
    await room(page, 'pond').click()
    const rows = chat.locator('li')
    assert.equal(await rows.count(), 300)
    await layout(page)
    await assertBottom(page)
    await placeRow(page, 'pond-150', -7)
    const readingRow = page.locator('[data-message-id="pond-150"]')
    const readingTop = () => readingRow.evaluate((row) => row.getBoundingClientRect().top)
    const beforeEnrichment = await readingTop()
    const above = page.locator('[data-message-id="pond-149"]')
    await page.evaluate(() => window.finishPondLookup())
    const wide = above.getByRole('img', { name: 'Wide' }).first()
    await wide.waitFor({ state: 'attached' })
    await layout(page)
    await assertPlace(page, 'pond-150', -7)
    assertPixels(await readingTop(), beforeEnrichment)
    const reserved = await wide.boundingBox()
    assertPixels(reserved.width, 84)
    assertPixels(reserved.height, 33.6)
    assert.equal(
      gifRequests.has('/replay/rare.gif'),
      false,
      'far-off artwork has not been requested',
    )
    assert.equal(
      gifRequests.has('/replay/fern-wave.gif'),
      false,
      'the background chat has not loaded artwork',
    )
    const before = await above.boundingBox()
    // Keep scrolling while the image is pending. A chat update can arrive in the
    // same frame as the fallback, before the browser reports the row's new size.
    await placeRow(page, 'pond-153', -4)
    await placeRow(page, 'pond-150', -7)
    const beforeFailure = await readingTop()
    await above.evaluate((row) => {
      const observer = new MutationObserver(() => {
        if (row.querySelector('img')) return

        observer.disconnect()
        window.chatReplay.deleteMessage('pond', 'pond-10')
      })
      observer.observe(row, { subtree: true, childList: true })
    })
    failure.resolve()
    await wide.waitFor({ state: 'detached' })
    await page.locator('[data-message-id="pond-10"].deleted').waitFor()
    await layout(page)
    assert.equal(
      await page.locator('[data-message-id="pond-10"]').getAttribute('aria-description'),
      'Deleted message',
    )
    const after = await above.boundingBox()
    assert.ok(after.height < before.height, 'the failed images shrink the row above the reader')
    await assertPlace(page, 'pond-150', -7)
    assertPixels(await readingTop(), beforeFailure)
    await assertUnread(page, 'pond', false)

    await page
      .locator('[data-message-id="pond-151"]')
      .getByRole('button', { name: "Copy River's message to draft" })
      .click()
    assert.equal(await copyDraft(draft), originalText)
    await placeRow(page, 'pond-75', -5)
    const rare = chat.getByRole('img', { name: 'Rare', exact: true })
    await page.waitForFunction(() => document.querySelector('img[alt="Rare"]')?.naturalWidth === 70)
    assert.equal(await rare.isVisible(), true)
    assert.ok(gifRequests.has('/replay/rare.gif'), 'scrolling to the older row loads its artwork')
    await placeRow(page, 'pond-150', -7)
    await room(page, 'fern').click()
    await layout(page)
    assert.equal(await rows.count(), 300)
    assert.equal(await draft.innerText(), '')
    await assertUnread(page, 'fern', false)
    await assertBottom(page)
    const last = page.locator('[data-message-id="fern-299"]')
    const pending = await last.boundingBox()
    lateImage.resolve()
    await page.waitForFunction(
      () => document.querySelector('img[src="/replay/late.gif"]')?.naturalWidth === 70,
    )
    await layout(page)
    assert.ok(
      (await last.boundingBox()).height > pending.height,
      'the decoded emotes wrap onto additional lines',
    )
    await assertBottom(page)
    await assertUnread(page, 'fern', false)
    assert.ok(gifRequests.has('/replay/fern-wave.gif'), 'the active chat loaded its own Wave')
    await draft.fill('fern draft')
    await placeRow(page, 'fern-140', -5)
    const fernLine = page.locator('[data-message-id="fern-140"] p')
    assert.equal(await fernLine.textContent(), 'Hat before  ')
    assert.equal(await fernLine.getByRole('img', { name: 'Wave Hat', exact: true }).count(), 1)
    await messages(page, 'pond', 300)
    await assertUnread(page, 'pond', true)
    await room(page, 'pond').click()
    // Returning mounts the visible images again. Measure after both failed CDN tiers settle.
    await chat.locator('[data-message-id="pond-149"]').waitFor()
    await wide.waitFor({ state: 'detached' })
    await layout(page)
    await assertPlace(page, 'pond-150', -7)
    assert.equal(await copyDraft(draft), originalText)
    await assertUnread(page, 'pond', false)
    await messages(page, 'pond', 301, 300)
    await assertPlace(page, 'pond-150', -7)
    assert.ok(
      (await rows.count()) <= 600,
      'the reading window and the latest messages stay bounded',
    )
    await room(page, 'fern').click()
    await layout(page)
    await assertPlace(page, 'fern-140', -5)
    assert.equal(await draft.innerText(), 'fern draft')
    await page.getByRole('button', { name: 'Jump to latest' }).click()
    await verifyClampedPosition(page)
    await verifyModerationAtBottom(page)
    assert.deepEqual(await page.evaluate(() => [...window.chatReplay.catalogueReads].sort()), [
      '51',
      '72',
      'global',
    ])
  } finally {
    failure.resolve()
    lateImage.resolve()
  }
}

async function verifyModerationAtBottom(page) {
  const chat = timeline(page)
  await chat.press('End')

  for (const background of [false, true]) {
    await page.evaluate((id) => {
      window.chatReplay.publish('fern', {
        kind: 'message',
        id: `tall-${id}`,
        senderId: `tail-author-${id}`,
        senderName: 'River',
        timestamp: '2026-11-29T10:01:00Z',
        text: 'Last message\n'.repeat(6),
      })
    }, background)
    await chat.locator('[data-message-id="tall-' + background + '"]').waitFor()
    await layout(page)
    await chat.evaluate((view) => {
      view.dispatchEvent(new WheelEvent('wheel', { bubbles: true, deltaY: -5 }))
      view.scrollTop -= 5
    })
    await layout(page)
    const jump = page.getByRole('button', { name: 'Jump to latest' })
    assert.ok(await jump.isVisible())
    if (background) await room(page, 'pond').click()
    await page.evaluate((id) => {
      window.chatReplay.publish('fern', {
        kind: 'clear-sender',
        eventId: `clear-tail-${id}`,
        senderId: `tail-author-${id}`,
        timestamp: '2026-11-29T10:02:00Z',
      })
      window.chatReplay.messages('fern', id ? 310 : 308, 1)
    }, background)
    if (background) await room(page, 'fern').click()
    await chat.locator('[data-message-id="tall-' + background + '"].deleted').waitFor()
    await layout(page)
    assert.ok(await jump.isVisible(), 'the moderated row keeps the reading position')
    await jump.click()
    await assertBottom(page)
    await messages(page, 'fern', background ? 311 : 309)
    await assertBottom(page)
    await assertUnread(page, 'fern', false)
  }
}

async function verifyClampedPosition(page) {
  const failure = Promise.withResolvers()
  await page.route('**/replay/tail.webp', async (route) => {
    await failure.promise
    await route.abort()
  })

  try {
    await page.evaluate(() => {
      const fragments = Array.from({ length: 12 }, () => [
        { kind: 'emote', text: 'X', src: '/replay/tail.webp', width: 70, height: 28 },
        { kind: 'text', text: ' ' },
      ]).flat()
      window.chatReplay.publish('fern', {
        kind: 'message',
        id: 'tail',
        senderId: '1',
        senderName: 'River',
        timestamp: '2026-11-29T10:01:00Z',
        fragments,
        text: fragments.map((part) => part.text).join(''),
      })
    })
    const list = timeline(page)
    await list.locator('[data-message-id="tail"] img').first().waitFor()
    await layout(page)
    await assertBottom(page)
    await list.evaluate((view) => {
      view.dispatchEvent(new WheelEvent('wheel', { bubbles: true, deltaY: -5 }))
      view.scrollTop -= 5
    })
    await layout(page)
    const saved = await firstVisibleRow(page)
    const jump = page.getByRole('button', { name: 'Jump to latest' })
    assert.ok(await jump.isVisible())
    failure.resolve()
    await page.locator('[data-message-id="tail"] img').first().waitFor({ state: 'detached' })
    await layout(page)
    await assertBottom(page)
    assert.ok(await jump.isVisible(), 'a shrinking last row keeps the viewer in history')
    await messages(page, 'fern', 301, 6)
    await assertPlace(page, saved.id, saved.offset)
    await assertUnread(page, 'fern', true)
  } finally {
    failure.resolve()
  }
}
