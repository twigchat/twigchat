import assert from 'node:assert/strict'
import { copyDraft } from './draft-clipboard.mjs'
import { assertPixels } from './timeline.mjs'
import { fileURLToPath } from 'node:url'

const animation = fileURLToPath(
  new URL('../../tests/fixtures/animated-reaction.gif', import.meta.url),
)
const stackText = 'Wave  Hat Flower'
const prefix = 'who put the wide reaction here? '
const suffix = ' beside these words and then some more'

async function paragraphLayout(row) {
  return row.locator('p').evaluate((p) => {
    const box = p.getBoundingClientRect()
    const textNodes = [...p.childNodes].filter(
      (node) => node.nodeType === Node.TEXT_NODE && node.textContent.trim(),
    )
    const range = document.createRange()
    range.selectNodeContents(textNodes[0])
    const firstLine = range.getClientRects()[0]
    range.selectNodeContents(textNodes.at(-1))
    const suffixLines = [...range.getClientRects()]

    return {
      height: box.height,
      wrapped: suffixLines.at(-1).top > firstLine.top + 1,
      suffixLines: suffixLines.map((rect) => [rect.left - box.left, rect.top - box.top]),
    }
  })
}

export async function verifyEmoteStacks(page) {
  await page.route('**/replay/wave.gif', (route) =>
    route.fulfill({ path: animation, contentType: 'image/gif' }),
  )
  await page.route('**/replay/*.svg', (route) =>
    route.fulfill({
      contentType: 'image/svg+xml',
      body: route.request().url().endsWith('/hat.svg')
        ? '<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"><path d="M8 0h16v8H8z"/></svg>'
        : '<svg xmlns="http://www.w3.org/2000/svg" width="20" height="28"><circle cx="10" cy="14" r="4"/></svg>',
    }),
  )
  await page.route('**/replay/missing.webp', (route) => route.abort())
  await page.getByRole('button', { name: 'Open pond chat', exact: true }).click()

  const lines = {
    base: prefix + 'Wave' + suffix,
    reaction: prefix + stackText + suffix,
    broken: 'Hat 😄 Wave  Hat Missing',
  }
  await page.evaluate((lines) => {
    for (const [id, text] of Object.entries(lines)) {
      window.chatReplay.publish('pond', {
        kind: 'message',
        id,
        text,
        senderId: 'river',
        senderName: 'River',
        timestamp: '2026-11-29T10:00:00Z',
        fragments: [{ kind: 'text', text }],
      })
    }
  }, lines)

  const row = page.locator('[data-message-id="reaction"]')
  const stack = row.getByRole('img', { name: stackText.replace('  ', ' '), exact: true })
  await stack.waitFor()
  const geometry = await stack.evaluate(async (stack) => {
    const images = [...stack.querySelectorAll('img')]
    await Promise.all(images.map((image) => image.decode()))
    const box = stack.getBoundingClientRect()
    const paintOrder = document
      .elementsFromPoint(box.left + box.width / 2, box.top + box.height / 2)
      .filter((node) => images.includes(node))
      .map((image) => image.getAttribute('src'))

    return {
      footprint: [box.width, box.height],
      align: getComputedStyle(stack).verticalAlign,
      sameBox: images.every((image) => {
        const layer = image.getBoundingClientRect()
        return (
          layer.x === box.x &&
          layer.y === box.y &&
          layer.width === box.width &&
          layer.height === box.height
        )
      }),
      paintOrder,
    }
  })
  assertPixels(geometry.footprint[0], 84)
  assertPixels(geometry.footprint[1], 33.6)
  assert.equal(geometry.align, 'text-bottom')
  assert.ok(geometry.sameBox)
  assert.deepEqual(geometry.paintOrder, [
    '/replay/flower.svg',
    '/replay/hat.svg',
    '/replay/wave.gif',
  ])
  const control = page.locator('[data-message-id="base"]')
  const layout = await paragraphLayout(row)
  assert.ok(layout.wrapped, 'the mixed message wraps')
  assert.deepEqual(
    layout,
    await paragraphLayout(control),
    'layers preserve wrapping and trailing text position',
  )

  const first = await stack.screenshot()
  let frame = first
  const deadline = Date.now() + 3000
  while (first.equals(frame) && Date.now() < deadline) frame = await stack.screenshot()
  assert.ok(!first.equals(frame), 'the rendered base advances to a different frame')

  await page.evaluate(() => window.chatReplay.deleteMessage('pond', 'reaction'))

  await page.locator('[data-message-id="reaction"].deleted').waitFor()
  assert.equal(await row.getAttribute('aria-description'), 'Deleted message')
  assert.equal(await row.locator('p').evaluate((p) => getComputedStyle(p).filter), 'none')
  await row.getByRole('button', { name: "Copy River's message to draft" }).click()
  assert.equal(
    await copyDraft(page.getByRole('textbox', { name: 'Message draft' })),
    lines.reaction,
  )
  const broken = page.locator('[data-message-id="broken"]')
  await broken.getByText(lines.broken, { exact: true }).waitFor()
  await broken.getByRole('button', { name: "Copy River's message to draft" }).click()
  assert.equal(await copyDraft(page.getByRole('textbox', { name: 'Message draft' })), lines.broken)
}
