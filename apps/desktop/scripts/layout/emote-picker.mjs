import assert from 'node:assert/strict'
import { room } from './timeline.mjs'
import { copyDraft, copySelection } from './draft-clipboard.mjs'

export function largeCatalogue() {
  const entries = Array.from({ length: 1800 }, (_, i) => {
    const name = 'Wave' + String(i).padStart(4, '0')

    const src = '/replay/' + name + '.gif'
    return [
      name,
      {
        id: name,
        src,
        srcset: `${src} 32w, /replay/${name}-large.gif 128w`,
        width: 32,
        height: 32,
      },
    ]
  })

  window.rankingReplay = { rooms: { 51: Object.fromEntries(entries) }, read: () => ({}) }
}

export async function verifyLargePicker(page) {
  const requested = new Set()
  await page.route('**/replay/Wave*.gif', (route) => {
    requested.add(route.request().url())
    return route.fulfill({
      contentType: 'image/svg+xml',
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"/>',
    })
  })
  await room(page, 'pond').click()
  const draft = page.getByRole('textbox', { name: 'Message draft' })
  await draft.fill('hey everyone')
  await draft.press('Home')
  await draft.press('Control+ArrowRight')
  await page.getByRole('button', { name: 'Open emotes' }).click()
  const dialog = page.getByRole('dialog', { name: 'Emotes' })
  const first = dialog.getByRole('button', { name: 'Wave0000' })
  const last = dialog.getByRole('button', { name: 'Wave1799' })
  await first.waitFor()
  await page.waitForFunction(() => {
    const results = document.querySelector('[aria-label="Emotes"] .results')
    const bottom = results.getBoundingClientRect().bottom
    const visible = [...results.querySelectorAll('.tiles button[aria-label^="Wave"]')].filter(
      (button) => button.getBoundingClientRect().top < bottom,
    )
    return visible.length > 0 && visible.every((button) => button.querySelector('img')?.naturalWidth)
  })
  const approach = await dialog.locator('.results').evaluate((results) => {
    const bottom = results.getBoundingClientRect().bottom + 96
    return [...results.querySelectorAll('.tiles button[aria-label^="Wave"]')].filter(
      (button) => button.getBoundingClientRect().top < bottom,
    ).length
  })
  assert.ok(
    requested.size <= approach,
    `${requested.size} thumbnail requests on open for ${approach} visible or nearby tiles`,
  )
  assert.ok(![...requested].some((url) => url.includes('Wave1799') || url.endsWith('-large.gif')))
  const bounds = await dialog.boundingBox()
  const { width, height } = page.viewportSize()
  assert.ok(
    bounds.x >= 0 &&
      bounds.x + bounds.width <= width &&
      bounds.y >= 0 &&
      bounds.y + bounds.height <= height,
  )
  await page.mouse.move(0, 0)
  await page.keyboard.press('Tab')
  await last.evaluate((button) => {
    button.scrollIntoView({ block: 'end' })
    button.focus()
  })
  await page.waitForFunction(() =>
    [...document.images].some((img) => img.src.endsWith('/Wave1799.gif') && img.naturalWidth),
  )
  await page.getByRole('tooltip').locator('img').waitFor()
  await first.locator('img').waitFor({ state: 'detached' })
  const filter = dialog.getByRole('searchbox')
  await filter.fill('no matching emote')
  await dialog.getByText('No matching emotes.').waitFor()
  await filter.fill('1799')
  await last.locator('img').waitFor()
  await last.click()
  assert.equal(await page.locator('[data-tooltip="Draft character count"]').textContent(), '21')
  await page.keyboard.press('Control+z')
  assert.equal(await draft.innerText(), 'hey everyone')
  await draft.press('End')
  await page.getByRole('button', { name: 'Open emotes' }).click()
  await dialog.getByRole('searchbox').fill('1799')
  await last.click()
  assert.equal(await copyDraft(draft), 'hey everyone Wave1799')
}

export async function verifyTwitchPicker(page) {
  await page.route('**/replay/twitch-Karma.svg', (route) =>
    route.fulfill({
      contentType: 'image/svg+xml',
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="28" height="28"/>',
    }),
  )
  await room(page, 'pond').click()
  const smiley = page.getByRole('button', { name: 'Open emotes' })
  await smiley.click()
  const dialog = page.getByRole('dialog', { name: 'Emotes' })
  const filter = dialog.getByRole('searchbox')
  await filter.fill('Ka')
  const twitch = dialog.getByRole('region', { name: 'Twitch', exact: true })
  const publicGroup = dialog.getByRole('region', { name: '7TV', exact: true })
  await publicGroup.getByRole('button', { name: 'Kappa' }).waitFor()
  assert.equal(await twitch.count(), 0)
  await page.evaluate(() => {
    const lookup = window.viewerEmoteLookup
    window.viewerEmoteLookup = async (args) => {
      if (args.viewerId === '1')
        await new Promise((resolve) => {
          window.finishLookup = resolve
        })
      return lookup(args)
    }
    window.chatReplay.signIn({ id: '1', login: 'viewer', canReadEmotes: true })
  })
  await page.waitForFunction(() => !!window.finishLookup)
  await page.evaluate(() => window.finishLookup())
  const karma = twitch.getByRole('button', { name: 'Karma' })
  await karma.waitFor()
  assert.equal(await twitch.locator('.tiles button').count(), 1)
  const provider = publicGroup.getByRole('button', { name: '7TV', exact: true })
  await provider.click()
  assert.equal(await provider.getAttribute('aria-expanded'), 'false')
  assert.equal(await publicGroup.locator('.tiles button').count(), 0)
  assert.ok(await karma.isVisible())
  await provider.press('Space')
  assert.equal(await dialog.getByRole('button', { name: 'Kappa' }).count(), 1)
  await karma.click()
  const draft = page.getByRole('textbox', { name: 'Message draft' })
  assert.equal(
    await draft.getByRole('img', { name: 'Karma' }).getAttribute('src'),
    '/replay/twitch-Karma.svg',
  )
  assert.equal(await copyDraft(draft), 'Karma')
  await page.getByRole('button', { name: 'Send message' }).click()
  assert.equal(await page.evaluate(() => window.chatReplay.sends.at(-1).text), 'Karma')
  await smiley.click()
  await publicGroup.getByRole('button', { name: 'Keepo' }).click()
  await page.getByRole('button', { name: 'Send message' }).click()
  await draft.fill('K')
  await draft.press('Tab')
  assert.equal(await copyDraft(draft), 'Keepo')
  await smiley.click()
  await filter.fill('K')
  assert.deepEqual(
    await publicGroup
      .locator('.tiles button')
      .evaluateAll((buttons) => buttons.map((button) => button.getAttribute('aria-label'))),
    ['Kappa', 'Keepo', 'Koi'],
  )
  await page.evaluate(() => window.chatReplay.signOut())
  await twitch.waitFor({ state: 'detached' })
  await publicGroup.getByRole('button', { name: 'Kappa' }).waitFor()
  await page.evaluate(() => {
    window.finishLookup = undefined
    window.chatReplay.signIn({ id: '1', login: 'viewer', canReadEmotes: true })
  })
  await page.waitForFunction(() => !!window.finishLookup)
  await page.evaluate(() => {
    window.chatReplay.signIn({ id: '2', login: 'second', canReadEmotes: true })
    window.finishLookup()
  })
  await page.waitForFunction(() => window.chatReplay.viewerEmoteReads.at(-1)?.viewerId === '2')
  assert.equal(await twitch.count(), 0)
}

export async function verifyPickerEditing(page) {
  await page.route('**/replay/*.svg', (route) =>
    route.fulfill({
      contentType: 'image/svg+xml',
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"/>',
    }),
  )
  await page.evaluate(() => window.chatReplay.signOut())
  await room(page, 'pond').click()
  const draft = page.getByRole('textbox', { name: 'Message draft' })
  const smiley = page.getByRole('button', { name: 'Open emotes' })
  const picker = page.getByRole('dialog', { name: 'Emotes' })
  const filter = picker.getByRole('searchbox', { name: 'Filter emotes' })

  await draft.fill('hey there everyone')
  await draft.press('Home')
  await draft.press('Control+ArrowRight')
  for (let i = 0; i < 5; i++) await draft.press('Shift+ArrowRight')
  assert.equal(await copySelection(draft), 'there')
  assert.ok(await smiley.isEnabled(), 'a signed-out viewer can open the picker')
  await smiley.click()
  await page.keyboard.type('APP')
  assert.equal(await filter.inputValue(), 'APP')
  const choice = picker.getByRole('button', { name: 'Kappa', exact: true })
  await page.keyboard.press('Tab')
  assert.ok(
    await picker
      .getByRole('button', { name: '7TV', exact: true })
      .evaluate((el) => el === document.activeElement),
  )
  await page.keyboard.press('Tab')
  assert.ok(await choice.evaluate((el) => el === document.activeElement))
  await page.keyboard.press('Enter')
  await draft.getByRole('img', { name: 'Kappa' }).waitFor()
  assert.equal(await page.locator('[data-tooltip="Draft character count"]').textContent(), '18')
  await page.keyboard.press('Control+z')
  assert.equal(await draft.innerText(), 'hey there everyone')
  assert.equal(await copySelection(draft), 'there')

  await draft.press('ArrowRight')
  for (let i = 0; i < 5; i++) await draft.press('Shift+ArrowLeft')
  await smiley.click()
  await page.keyboard.press('Escape')
  assert.ok(await draft.evaluate((el) => el === document.activeElement))
  assert.equal(await copySelection(draft), 'there')
  assert.equal(await draft.evaluate(() => getSelection().direction), 'backward')

  await smiley.focus()
  await page.keyboard.press('Enter')
  assert.ok(await filter.evaluate((el) => el === document.activeElement))
  await picker.getByRole('button', { name: '4House' }).click()
  assert.equal(
    await draft.getByRole('img', { name: '4House' }).getAttribute('src'),
    '/replay/pond-house.svg',
  )
  await room(page, 'fern').click()
  await smiley.click()
  await picker.getByRole('button', { name: '4House' }).click()
  assert.equal(
    await draft.getByRole('img', { name: '4House' }).getAttribute('src'),
    '/replay/fern-house.svg',
  )
  await page.evaluate(() => window.chatReplay.signIn())
  await room(page, 'pond').click()
  await page.getByRole('button', { name: 'Send message' }).click()
  assert.deepEqual(await page.evaluate(() => window.chatReplay.sends), [
    { login: 'pond', text: 'hey 4House everyone' },
  ])

  await smiley.click()
  await room(page, 'fern').click()
  await picker.waitFor({ state: 'detached' })
  assert.equal(await copyDraft(draft), '4House')
  await room(page, 'pond').click()
  assert.equal(await copyDraft(draft), '')
}

export async function verifySelectionDuringLookup(page) {
  await room(page, 'pond').click()
  const draft = page.getByRole('textbox', { name: 'Message draft' })
  const smiley = page.getByRole('button', { name: 'Open emotes' })
  const picker = page.getByRole('dialog', { name: 'Emotes' })
  const viewer = { id: '1', login: 'viewer', canReadEmotes: true }
  await page.evaluate((viewer) => window.chatReplay.signIn(viewer), viewer)
  await page.waitForFunction(() => window.chatReplay.viewerEmoteReads.length > 0)
  await draft.fill('Bir')
  await draft.press('Tab')
  await draft.getByRole('img', { name: 'BirchSub' }).waitFor()

  for (const action of ['dismiss', 'pick']) {
    await page.evaluate(() => window.chatReplay.signOut())
    await draft.getByText('BirchSub', { exact: true }).waitFor()
    await draft.press('Home')
    await draft.press('ArrowRight')
    for (let i = 0; i < 3; i++) await draft.press('Shift+ArrowRight')
    assert.equal(await copySelection(draft), 'irc')

    await smiley.click()
    await page.evaluate((viewer) => window.chatReplay.signIn(viewer), viewer)
    await picker.getByRole('button', { name: 'BirchSub' }).waitFor()

    if (action === 'dismiss') {
      await page.keyboard.press('Escape')
      assert.equal(await copySelection(draft), 'irc')
    } else {
      await picker.getByRole('button', { name: 'Kappa' }).click()
      assert.equal(await copyDraft(draft), 'B Kappa hSub')
    }
  }
}
