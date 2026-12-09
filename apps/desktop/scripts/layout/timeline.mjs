import assert from 'node:assert/strict'
import { defaultMessageQueueDelayMs } from '../../src/features/settings/chatTiming.ts'

// Layout engines round fractional CSS pixels when sizing an image by its aspect ratio.
export function assertPixels(actual, expected) {
  assert.ok(
    Math.abs(actual - expected) < 0.1,
    `expected ${expected} CSS pixels, measured ${actual}`,
  )
}

export function room(page, login) {
  return page.getByRole('button', { name: `Open ${login} chat`, exact: true })
}

export function timeline(page) {
  return page.getByRole('region', { name: 'Chat timeline' })
}

export async function layout(page) {
  await page.evaluate(
    () => new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve))),
  )
}

export async function messages(page, login, start, count = 1) {
  await page.evaluate(
    ([chat, first, length]) => window.chatReplay.messages(chat, first, length),
    [login, start, count],
  )
  await settleChat(page)
}

// Wait through the visible timeline's delivery window before measuring layout.
export async function settleChat(page) {
  await page.waitForTimeout(defaultMessageQueueDelayMs + 10)
  await layout(page)
}

export async function placeRow(page, id, offset) {
  await timeline(page)
    .locator('[data-message-id="' + id + '"]')
    .waitFor()
  await timeline(page).evaluate(
    (list, [id, offset]) => {
      const row = list.querySelector(`[data-message-id="${id}"]`)
      // The replay positions a row exactly after declaring the reader's scroll gesture.
      list.dispatchEvent(new WheelEvent('wheel', { deltaY: -1 }))
      list.scrollTop += row.getBoundingClientRect().top - list.getBoundingClientRect().top - offset
    },
    [id, offset],
  )
  await layout(page)
  await assertPlace(page, id, offset)
}

export function firstVisibleRow(page) {
  return timeline(page).evaluate((list) => {
    const top = list.getBoundingClientRect().top
    const row = [...list.querySelector('ol').children].find(
      (child) => child.getBoundingClientRect().bottom > top,
    )

    return { id: row.dataset.messageId, offset: row.getBoundingClientRect().top - top }
  })
}

export async function assertPlace(page, id, offset) {
  const first = await firstVisibleRow(page)
  assert.equal(first.id, id, 'first visible row')
  assert.ok(
    Math.abs(first.offset - offset) <= 1,
    `row offset ${first.offset}, expected ${offset} ± 1 CSS pixel`,
  )
}

export async function assertUnread(page, login, unread) {
  const button = room(page, login)
  assert.equal(await button.locator('.unread').isVisible(), unread, `${login} unread dot`)
  assert.equal(
    (await button.getAttribute('aria-description'))?.includes('Unread') ?? false,
    unread,
    `${login} accessible unread state`,
  )
}

export async function assertBottom(page) {
  const gap = await timeline(page).evaluate(
    (view) =>
      view.querySelector('ol').getBoundingClientRect().bottom - view.getBoundingClientRect().bottom,
  )
  assert.ok(Math.abs(gap) <= 1, `gap below the last message was ${gap} CSS pixels`)
}
