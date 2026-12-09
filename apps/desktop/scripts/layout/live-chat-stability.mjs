import assert from 'node:assert/strict'
import { assertStablePaint } from './chat-paint-stability.mjs'
import { stabilityArtwork } from './chat-stability.mjs'
import { layout, timeline } from './timeline.mjs'

export async function verifyLiveChatStability(page, login) {
  await page.mouse.move(5, 5)
  await stabilityArtwork(page)
  const warmup = 3000
  await page.evaluate(
    ({ login, warmup }) => {
      window.publishRollingMessage = (i) => {
        const fragments = [
          { kind: 'text', text: 'Over the bridge. ' },
          ...Array.from({ length: i < warmup ? 1 + (i % 9) : 1 }, (_, n) => [
            {
              kind: 'emote',
              text: 'Wave',
              src: `/replay/stable-${i < warmup ? [28, 70, 19][(i + n) % 3] : 28}.svg`,
              width: i < warmup ? [28, 70, 19][(i + n) % 3] : 28,
              height: 28,
            },
            { kind: 'text', text: ' ' },
          ]).flat(),
        ]
        window.chatReplay.publish(login, {
          kind: 'message',
          id: `rolling-${i}`,
          senderId: '777',
          senderName: 'River',
          ...(login === 'sunset'
            ? {
                senderAvatarUrl: '/replay/stable-28.svg',
                kickBadges: [{ kind: 'moderator', text: 'Moderator' }],
              }
            : { badges: ['moderator/1'] }),
          timestamp: '2026-12-09T10:00:00Z',
          text: fragments.map((part) => part.text).join(''),
          fragments,
        })
      }
      for (let i = 0; i <= warmup; i++) window.publishRollingMessage(i)
    },
    { login, warmup },
  )
  const chat = timeline(page)
  const newest = chat.locator(`[data-message-id="rolling-${warmup}"]`)
  await newest.locator('img.chat-inline-emote').waitFor()
  await newest.evaluate(async (row) => {
    await Promise.all(
      [...row.querySelectorAll('img')].map((image) => image.decode().catch(() => {})),
    )
  })
  await layout(page)
  // Compare metadata pixels across identical replacement rows. New img elements
  // can paint their cached artwork a frame later; their positions are measured below.
  const trace = await assertStablePaint(page, newest.locator('header'), () =>
    chat.evaluate(async (view, warmup) => {
      const positions = () => {
        const row = [...view.querySelector('ol').children].findLast(
          (row) => !row.classList.contains('preparing'),
        )
        return [
          row,
          row.querySelector('p'),
          row.querySelector('.sender'),
          row.querySelector('time'),
          row.querySelector('.profile-photo'),
        ]
          .filter(Boolean)
          .map((part) => part.getBoundingClientRect().top)
      }
      const baseline = positions()
      const samples = []
      const frame = async () => {
        await new Promise(requestAnimationFrame)
        samples.push(positions().map((top, index) => top - baseline[index]))
      }
      for (let i = warmup + 1; i <= warmup + 24; i++) {
        window.publishRollingMessage(i)
        await frame()
        await frame()
      }
      let quietFrames = 0
      for (let i = 0; i < 240 && quietFrames < 15; i++) {
        await frame()
        const tail = view.querySelector(`[data-message-id="rolling-${warmup + 24}"]`)
        quietFrames = tail && !tail.classList.contains('preparing') ? quietFrames + 1 : 0
      }
      if (quietFrames < 15) throw new Error('the measured live burst did not reach the timeline')
      return samples
    }, warmup),
  )
  const movement = Math.max(...trace.flat().map(Math.abs))
  assert.ok(movement < 0.1, `identical newest message parts moved ${movement} CSS pixels`)
  assert.equal(
    await chat.locator('li').count(),
    300,
    'live history stays bounded after repeated rollover',
  )
  assert.equal(await page.getByRole('button', { name: 'Jump to latest' }).count(), 0)
}
