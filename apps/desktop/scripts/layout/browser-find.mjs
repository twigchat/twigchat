import assert from 'node:assert/strict'
import { assertBottom, assertPixels, layout, messages, timeline } from './timeline.mjs'

export async function verifyBrowserFind(page, login) {
  await page.route('**/replay/find-art-*.svg', (route) =>
    route.fulfill({
      contentType: 'image/svg+xml',
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="280" height="28"><rect width="100%" height="100%" fill="#507090"/></svg>',
    }),
  )
  await page.evaluate((login) => {
    for (let i = 0; i < 100; i++) {
      window.chatReplay.publish(login, {
        kind: 'message',
        id: `${login}-${i}`,
        senderId: 'river',
        senderName: 'River',
        timestamp: '2026-12-09T10:00:00Z',
        text: [20, 50, 80].includes(i)
          ? 'A river lantern beside the bridge.'
          : `Message ${i}. Over the bridge.`,
        ...([20, 50, 80].includes(i)
          ? {
              fragments: [
                { kind: 'text', text: 'A river lantern beside the bridge. ' },
                { kind: 'emote', text: 'Wave', src: `/replay/find-art-${i}.svg` },
              ],
            }
          : {}),
      })
    }
  }, login)
  const chat = timeline(page)
  await chat.locator(`[data-message-id="${login}-99"]`).waitFor()
  await layout(page)
  await page.getByRole('textbox', { name: 'Message draft' }).focus()

  for (const [step, id] of [20, 50, 80, 50].entries()) {
    const result = await page.evaluate(
      ({ login, step }) => {
        const selection = window.getSelection()
        if (step === 0) selection.removeAllRanges()
        const found = window.find('river lantern', false, step === 3, true)
        if (!found) return { found }

        // Headless Find selects a range. Reveal it with native browser scrolling,
        // the same scrollIntoView path also used by keyboard focus and accessibility.
        const target = selection.getRangeAt(0).startContainer.parentElement
        target.scrollIntoView({ block: 'center' })
        const row = target.closest('[data-message-id]')
        const bounds = row.getBoundingClientRect()
        const view = document.querySelector('.timeline').getBoundingClientRect()
        const result = {
          found,
          id: row.dataset.messageId,
          revealed: bounds.top < view.bottom && bounds.bottom > view.top,
        }
        // A Vue patch can run before the browser dispatches the queued scroll event.
        window.chatReplay.messages(login, 100 + step * 400, 1)
        return result
      },
      { login, step },
    )
    assert.equal(result.found, true)
    assert.equal(result.id, `${login}-${id}`, 'next/previous browser match')
    assert.equal(result.revealed, true, 'the browser revealed the match before timeline handlers')
    await layout(page)
    const row = chat.locator(`[data-message-id="${login}-${id}"]`)
    const bounds = await row.boundingBox()
    const viewport = await chat.boundingBox()
    assert.ok(
      bounds.y < viewport.y + viewport.height && bounds.y + bounds.height > viewport.y,
      'timeline restoration must not undo the browser match',
    )
    const before = bounds.y
    await messages(page, login, 101 + step * 400, step === 0 ? 350 : 25)
    assertPixels((await row.boundingBox()).y, before)
    assert.ok(await page.getByRole('button', { name: 'Jump to latest' }).isVisible())
    if (step === 0) {
      await chat.evaluate((view) => {
        const height = view.clientHeight
        view.style.height = height + 80 + 'px'
        void view.clientHeight
        view.style.removeProperty('height')
      })
      await layout(page)
      assertPixels((await row.boundingBox()).y, before)
    }
  }
  await page.evaluate(() => window.getSelection().removeAllRanges())
  const foundRow = chat.locator(`[data-message-id="${login}-50"]`)
  const afterFind = (await foundRow.boundingBox()).y
  await messages(page, login, 1900, 25)
  assertPixels((await foundRow.boundingBox()).y, afterFind)
  await page.getByRole('button', { name: 'Jump to latest' }).click()
  await layout(page)
  await messages(page, login, 2000)
  await assertBottom(page)

  // Focus navigation has no Find shortcut or selected search range to detect.
  const old = chat.locator('li:not(.preparing)').first()
  await old.locator('.sender').evaluate((button) => button.focus())
  await layout(page)
  const bounds = await old.boundingBox()
  const viewport = await chat.boundingBox()
  assert.ok(
    bounds.y < viewport.y + viewport.height && bounds.y + bounds.height > viewport.y,
    'browser focus can reveal an offscreen message without a timeline gesture',
  )
}
