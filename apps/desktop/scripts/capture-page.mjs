import { fileURLToPath } from 'node:url'
import { startReplay } from './layout/replay-server.mjs'
import { fixtureResponse, seedConversation, seedWorkspace } from './layout/design-fixture.mjs'
import { room } from './layout/timeline.mjs'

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
  page.setDefaultTimeout(7500)
  await page.clock.setFixedTime(new Date('2026-11-30T18:45:00Z'))
  await page.goto(replay.url)
  const pond = room(page, 'pond')
  await pond.waitFor()
  await page.evaluate(() => window.chatReplay.signIn({ id: '1', login: 'brook' }))
  await pond.click()
  await page.evaluate(seedConversation)
  await page.locator('.timeline li:not(.preparing)').nth(19).waitFor()
  await page.getByRole('textbox', { name: 'Message draft' }).fill('I can bring the map.')
  await pond.dblclick()
  await page.setViewportSize({ width: 1240, height: 448 })
  await page.frameLocator('iframe').locator('svg').waitFor()
  await page.mouse.move(1, 1)
  await page.evaluate(async () => {
    await document.fonts.ready
    await Promise.all([...document.images].map((image) => image.decode().catch(() => undefined)))
    await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)))
  })
  await page.screenshot({
    path: fileURLToPath(new URL('../../page/public/assets/player-and-chat.png', import.meta.url)),
    animations: 'disabled',
    caret: 'hide',
  })
} finally {
  await replay.close()
}
