import { mkdir, writeFile } from 'node:fs/promises'
import { fileURLToPath } from 'node:url'
import { join } from 'node:path'
import { startReplay } from './layout/replay-server.mjs'
import { fixtureResponse, seedConversation, seedWorkspace } from './layout/design-fixture.mjs'
import { room } from './layout/timeline.mjs'

const directory = fileURLToPath(new URL('../../../.scratch/design/screenshots/', import.meta.url))
await mkdir(directory, { recursive: true })
const replay = await startReplay()
try {
  const context = await replay.browser.newContext({
    viewport: { width: 500, height: 1000 },
    deviceScaleFactor: 1,
    reducedMotion: 'reduce',
    timezoneId: 'UTC',
    locale: 'en-GB',
    serviceWorkers: 'block',
  })
  await context.route('**/*', fixtureResponse)
  await context.addInitScript(seedWorkspace)
  const page = await context.newPage()
  page.on('pageerror', (error) => console.error(error.message))
  page.setDefaultTimeout(7500)
  await page.clock.setFixedTime(new Date('2026-11-30T18:45:00Z'))
  await page.goto(replay.url)
  const pond = room(page, 'pond')
  const button = (name) => page.getByRole('button', { name, exact: true })
  const dialog = (name) => page.getByRole('dialog', { name, exact: true })
  const draft = page.getByRole('textbox', { name: 'Message draft' })
  const pictures = []

  async function capture(file, title, hover) {
    if (!hover) await page.mouse.move(1, 1)
    await page.evaluate(async () => {
      await document.fonts.ready
      await Promise.all([...document.images].map((img) => img.decode().catch(() => undefined)))
      await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)))
    })
    await page.screenshot({
      path: join(directory, file + '.png'),
      animations: 'disabled',
      caret: 'hide',
    })
    const { width, height } = page.viewportSize()
    pictures.push('| [' + title + '](' + file + '.png) | ' + width + ' × ' + height + ' |')
    console.log(file)
  }
  await pond.waitFor()
  await capture('home', 'Home')
  await button('Search chats').click()
  await page.getByRole('textbox', { name: 'Search Twitch channels' }).fill('river')
  await page
    .getByRole('list', { name: 'Matching Twitch channels' })
    .getByRole('button')
    .first()
    .waitFor()
  await capture('home-search', 'Search chats with Twitch results')
  await page.evaluate(() => {
    window.chatReplay.signIn({ id: '1', login: 'brook', canWhisper: true })
  })
  await pond.click()
  await page.evaluate(seedConversation)
  await page.locator('.timeline li:not(.preparing)').nth(19).waitFor()
  await draft.fill('I can bring the map.')
  await capture('chat-stacked', 'Stacked chat with a draft')
  const emote = page.locator('[data-message-id="line-15"] img[alt="Koi"]')
  await emote.hover()
  await page.getByRole('tooltip').getByText('Koi', { exact: false }).first().waitFor()
  await capture('emote-tooltip', 'Emote artwork and provider tooltip', true)
  const root = page.locator('[data-message-id="line-12"]')
  await root.hover()
  await root.getByRole('button', { name: "Reply to River's message" }).click()
  const thread = page.getByRole('region', { name: 'Reply thread' })
  await thread.locator('li:not(.preparing)').nth(4).waitFor()
  await capture('reply-thread', 'Active conversation above the draft')
  await page.setViewportSize({ width: 360, height: 420 })
  await capture('reply-thread-compact', 'Reply thread at minimum window size')
  await page.setViewportSize({ width: 500, height: 1000 })
  await button('Close reply thread').click()
  await root.getByRole('button', { name: 'View profile for River' }).click()
  await dialog('River').getByText('See you at the footbridge!').waitFor()
  await capture('chatter-profile', 'Chatter profile and archived messages')
  await button('Close River').click()
  for (const [command, title, file] of [
    ['Open emotes', 'Emotes', 'emote-picker'],
    ['Open notepad', 'Notepad', 'notepad'],
  ]) {
    await button(command).click()
    await dialog(title).waitFor()
    await capture(file, title)
    await button('Close ' + title).click()
  }
  await pond.hover()
  await page.getByRole('tooltip').waitFor()
  await capture('channel-tooltip', 'Live channel tooltip', true)
  await pond.press('Shift+F10')
  await page.getByRole('menuitem', { name: 'Open live', exact: true }).waitFor()
  await capture('channel-menu', 'Channel context menu')
  await page.getByRole('menuitem', { name: 'Manage stream links…' }).click()
  await dialog('Stream links for pond').waitFor()
  await capture('stream-links', 'Channel stream links')
  await button('Close Stream links for pond').click()
  await button('Open Account').click()
  await capture('account', 'Account')
  for (const [title, file] of [
    ['Twitch accounts', 'saved-accounts'],
    ['Message filters', 'message-filters'],
    ['User filters', 'user-filters'],
    ['Statistics', 'statistics'],
    ['Guides', 'guides'],
    ['Settings', 'settings'],
  ]) {
    await button(title).click()
    await dialog(title).waitFor()
    if (title === 'Guides') await button('Channel points and drops').click()
    await capture(file, title)
    if (title === 'Settings') {
      await dialog(title).getByRole('radio', { name: 'Inline' }).check()
      await dialog(title)
        .getByRole('spinbutton', { name: /Chat font size/ })
        .fill('150')
      await capture('settings-preview', 'Inline layout and 150% font preview')
      await button('Save').click()
    } else await button('Close ' + title).click()
  }
  await pond.click()
  await page.locator('.timeline li.inline:not(.preparing)').nth(19).waitFor()
  await capture('chat-inline', 'Inline chat at 150%')
  await page.evaluate(() =>
    window.chatReplay.inbox.onmessage({
      id: 'private',
      senderId: '72',
      senderLogin: 'fern',
      senderName: 'Fern',
      text: 'I found the marker, thank you!',
      timestamp: '2026-11-30T18:45:00Z',
    }),
  )
  await button('Open whisper from @fern').click()
  await page.getByText('I found the marker, thank you!').waitFor()
  await capture('whisper', 'Private conversation')
  await pond.dblclick()
  await page.setViewportSize({ width: 1460, height: 572 })
  await page.frameLocator('iframe').locator('svg').waitFor()
  await capture('wide-player', 'Wide player beside chat with a synthetic broadcast frame')
  await button('Open Home').click()
  await page.setViewportSize({ width: 500, height: 1000 })
  await page.evaluate(() => window.chatReplay.signOut())
  await pond.click()
  await draft.waitFor()
  await capture('guest-chat', 'Signed-out chat')

  await writeFile(
    join(directory, 'README.md'),
    [
      '# Twigchat design reference',
      '',
      'These PNGs capture the desktop Vue interface in headless Edge. The replay supplies fictional viewers, messages, artwork, account state, archive responses and a static broadcast. Each image is a full window at its native CSS size, including the Twigchat title bar.',
      '',
      'Regenerate locally from the project root with `pnpm --filter @twigchat/desktop screenshots:design`. The replay uses an isolated browser profile and a fixed UTC clock.',
      '',
      '| View | Window |',
      '| --- | --- |',
      ...pictures,
      '',
    ].join('\n'),
  )
} finally {
  await replay.close()
}
