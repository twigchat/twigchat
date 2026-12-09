import assert from 'node:assert/strict'
import { fileURLToPath } from 'node:url'
import desktopConfig from '../../src-tauri/tauri.conf.json' with { type: 'json' }
import { copyDraft } from './draft-clipboard.mjs'
import {
  assertPixels,
  assertPlace,
  layout,
  messages,
  placeRow,
  room,
  timeline,
} from './timeline.mjs'

const src = 'https://media4.giphy.com/media/wave/giphy.gif?cid=local&tag=a%2Fb'
const caption = '[Wave GIF]'
const animation = fileURLToPath(
  new URL('../../tests/fixtures/animated-reaction.gif', import.meta.url),
)

export async function verifyChatGifs(page) {
  // The Vite replay normally runs without the packaged webview's image policy.
  const images = desktopConfig.app.security.csp
    .split('; ')
    .find((directive) => directive.startsWith('img-src '))
  assert.ok(images)
  await page.evaluate((directive) => {
    const meta = document.createElement('meta')
    meta.httpEquiv = 'Content-Security-Policy'
    meta.content = directive
    document.head.append(meta)
  }, images)
  const release = Promise.withResolvers()
  await page.route(
    (url) => url.href === src,
    async (route) => {
      await release.promise
      await route.fulfill({ contentType: 'image/gif', path: animation })
    },
  )

  try {
    await room(page, 'pond').click()
    await messages(page, 'pond', 0, 6)
    await page.evaluate(
      ({ src, caption }) => {
        window.chatReplay.publish('pond', {
          kind: 'message',
          id: 'gif-only',
          senderId: '11',
          senderName: 'Fern',
          text: caption,
          timestamp: '2026-11-29T09:59:00Z',
          fragments: [{ kind: 'gif', text: caption, src }],
        })
        window.chatReplay.publish('pond', {
          kind: 'message',
          id: 'gif',
          senderId: '11',
          senderName: 'Fern',
          text: '🐸  ' + caption,
          timestamp: '2026-11-29T10:00:00Z',
          fragments: [
            { kind: 'text', text: '🐸  ' },
            { kind: 'gif', text: caption, src },
          ],
        })
      },
      { src, caption },
    )
    const line = timeline(page).locator('[data-message-id="gif"]')
    const image = line.getByRole('img', { name: caption })
    await image.waitFor()
    await messages(page, 'pond', 6, 24)
    await placeRow(page, 'pond-9', -4)
    const reserved = await image.boundingBox()
    const body = await line.locator('p').boundingBox()
    assertPixels(reserved.width, body.width * 0.75)
    assert.ok(reserved.height > 0)
    release.resolve()
    await image.evaluate((img) => img.decode())
    await layout(page)
    const only = timeline(page).locator('[data-message-id="gif-only"]')
    const onlyImage = only.getByRole('img', { name: caption })
    await onlyImage.evaluate((img) => img.decode())
    const bounds = await onlyImage.boundingBox()
    const metadata = await only.locator('header').boundingBox()
    const ratio = await onlyImage.evaluate((img) => img.naturalHeight / img.naturalWidth)
    assertPixels(bounds.height, bounds.width * ratio)
    assertPixels(bounds.y, metadata.y + metadata.height)
    await assertPlace(page, 'pond-9', -4)
    const mixed = await image.boundingBox()
    assertPixels(mixed.height, mixed.width * ratio)
    assert.equal(mixed.width, reserved.width)

    await page.evaluate(() => window.chatReplay.deleteMessage('pond', 'gif'))

    await page.locator('[data-message-id="gif"].deleted').waitFor()
    await line.scrollIntoViewIfNeeded()
    assert.equal(await line.getAttribute('aria-description'), 'Deleted message')
    assert.equal(await image.getAttribute('src'), src)
    await line.locator('[data-tooltip="Copy to draft"]').click()
    const draft = page.getByRole('textbox', { name: 'Message draft' })
    assert.equal(await copyDraft(draft), '🐸  ' + caption)
    const broken = src.replace('/wave/', '/missing/')
    await page.route(
      (url) => url.href === broken,
      (route) => route.abort(),
    )
    await page.evaluate(
      ({ src, caption }) => {
        window.chatReplay.publish('pond', {
          kind: 'message',
          id: 'missing-gif',
          senderId: '11',
          senderName: 'Fern',
          text: caption,
          timestamp: '2026-11-29T10:01:00Z',
          fragments: [{ kind: 'gif', text: caption, src }],
        })
      },
      { src: broken, caption },
    )
    const missing = timeline(page).locator('[data-message-id="missing-gif"]')
    await missing.scrollIntoViewIfNeeded()
    await missing.getByText(caption, { exact: true }).waitFor()
    assert.equal(await missing.getByRole('img', { name: caption }).count(), 0)
  } finally {
    release.resolve()
  }
}
