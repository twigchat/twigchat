import assert from 'node:assert/strict'
import { mkdtemp, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

export async function assertStablePaint(page, row, run) {
  const box = await row.boundingBox()
  const clip = {
    x: Math.ceil(box.x),
    y: Math.ceil(box.y),
    width: Math.floor(box.width) - 1,
    height: Math.min(60, Math.floor(box.height) - 1),
    scale: 1,
  }
  // The normal screenshot helper settles layout and can hide a transient shift.
  const cdp = await page.context().newCDPSession(page)
  const screenshot = async () =>
    Buffer.from((await cdp.send('Page.captureScreenshot', { clip })).data, 'base64')

  try {
    let before = await screenshot()
    let quietFrames = 0
    for (let i = 0; i < 20 && quietFrames < 3; i++) {
      const next = await screenshot()
      quietFrames = before.equals(next) ? quietFrames + 1 : 0
      before = next
    }
    assert.equal(quietFrames, 3, 'the initial artwork reached a quiet paint')

    let running = true
    let mismatch
    const pixels = (async () => {
      while (running) {
        const after = await screenshot()
        if (!before.equals(after)) mismatch ??= after
      }
    })()
    const action = run().finally(() => {
      running = false
    })
    const [result] = await Promise.all([action, pixels])
    if (mismatch) {
      const directory = await mkdtemp(join(tmpdir(), 'twigchat-scroll-failure-'))
      await writeFile(join(directory, 'before.png'), before)
      await writeFile(join(directory, 'during.png'), mismatch)
      assert.fail(`stationary message pixels changed, captures: ${directory}`)
    }
    return result
  } finally {
    await cdp.detach()
  }
}
