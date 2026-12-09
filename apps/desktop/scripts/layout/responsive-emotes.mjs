import assert from 'node:assert/strict'
import { room, timeline, assertPixels } from './timeline.mjs'

async function serveWideArtwork(page) {
  const requested = new Set()
  await page.route('https://cdn.7tv.app/emote/wide/*', (route) => {
    const url = route.request().url()
    requested.add(url.split('/').pop())
    const scale = Number(url.match(/(\d)x\.webp$/)[1])
    return route.fulfill({
      contentType: 'image/svg+xml',
      body: `<svg xmlns="http://www.w3.org/2000/svg" width="${70 * scale}" height="${28 * scale}"/>`,
    })
  })
  return requested
}

export async function verifyEmoteResolution(page, percent, expected) {
  const requested = await serveWideArtwork(page)
  await page.evaluate((percent) => {
    localStorage.setItem(
      'chatAppearance',
      JSON.stringify({ layout: 'inline', emoteSizePercent: percent }),
    )
  }, percent)
  await page.reload()
  await room(page, 'pond').click()
  const draft = page.getByRole('textbox', { name: 'Message draft' })
  await draft.fill('Wide')
  await draft.press('End')
  await draft.press('Space')
  const image = draft.getByRole('img', { name: 'Wide' })
  await page.waitForFunction(
    () => document.querySelector('[data-draft-emote="Wide"] img')?.naturalWidth,
  )
  const selected = await image.evaluate((img) => img.currentSrc.split('/').pop())
  assert.equal(selected, `${expected}x.webp`)
  assert.deepEqual([...requested], [selected])
  const box = await image.boundingBox()
  assertPixels(box.height, (33.6 * percent) / 100)
  assertPixels(box.width, box.height * 2.5)
}

export async function verifyUnknownEmoteDimensions(page) {
  const requests = []
  await page.route('**/unknown-width/*', (route) => {
    const scale = Number(route.request().url().split('/').pop())
    requests.push(scale)
    return route.fulfill({
      contentType: 'image/svg+xml',
      body: `<svg xmlns="http://www.w3.org/2000/svg" width="${84 * scale}" height="${28 * scale}"/>`,
    })
  })
  await room(page, 'pond').click()
  await page.evaluate(() => {
    window.chatReplay.publish('pond', {
      kind: 'message',
      id: 'uncatalogued',
      senderName: 'River',
      senderId: '5',
      timestamp: new Date().toISOString(),
      text: 'WideLegacy',
      fragments: [
        {
          kind: 'emote',
          text: 'WideLegacy',
          src: '/unknown-width/1',
          srcset: '/unknown-width/1 28w, /unknown-width/2 56w, /unknown-width/4 112w',
        },
      ],
    })
  })
  const image = timeline(page).getByRole('img', { name: 'WideLegacy' })
  await page.waitForFunction(() => {
    const img = document.querySelector('img[alt="WideLegacy"]')
    return img?.complete && img.getBoundingClientRect().width > 95 && img.currentSrc.endsWith('/2')
  })
  assert.deepEqual(requests, [2])
  await image.evaluate((img) => img.parentElement.style.setProperty('--chat-emote-scale', '3'))
  await page.waitForFunction(() => {
    const img = document.querySelector('img[alt="WideLegacy"]')
    return img.complete && img.currentSrc.endsWith('/4')
  })
  assert.deepEqual(requests, [2, 4])
}

export async function verifyCompactEmoteFallback(page) {
  const requests = []
  await page.route('https://cdn.7tv.app/emote/wide/*', (route) => {
    const file = route.request().url().split('/').pop()
    requests.push(file)
    return file === '1x.webp'
      ? route.fulfill({
          contentType: 'image/svg+xml',
          body: '<svg xmlns="http://www.w3.org/2000/svg" width="70" height="28"/>',
        })
      : route.abort()
  })
  await room(page, 'pond').click()
  const draft = page.getByRole('textbox', { name: 'Message draft' })
  await draft.fill('Wide')
  await draft.press('End')
  await draft.press('Space')
  await page.waitForFunction(() => {
    const img = document.querySelector('[data-draft-emote="Wide"] img')
    return img?.naturalWidth && img.currentSrc.endsWith('1x.webp')
  })
  assert.deepEqual(requests, ['2x.webp', '1x.webp'])
}

export async function verifyPickerThumbnailResolution(page) {
  const requested = await serveWideArtwork(page)
  await room(page, 'pond').click()
  await page.getByRole('button', { name: 'Open emotes' }).click()
  const tile = page
    .getByRole('dialog', { name: 'Emotes' })
    .getByRole('button', { name: 'Wide', exact: true })
  await page.waitForFunction(
    () => document.querySelector('[role="dialog"] img[alt="Wide"]')?.naturalWidth,
  )
  const selected = await tile.locator('img').evaluate((img) => img.currentSrc)
  assert.ok(selected.endsWith('/1x.webp'), selected)
  assert.deepEqual([...requested], ['1x.webp'])
  assertPixels((await tile.locator('img').boundingBox()).height, 28)
}
