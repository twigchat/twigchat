import assert from 'node:assert/strict'
import { mkdtemp, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { PNG } from 'pngjs'

export function samePaint(before, after) {
  if (before.length !== after.length || before.length % 4) return false
  if (before.equals(after)) return true
  // Windows can vary one SVG antialias pixel by five channel levels without
  // moving anything. Keep every other pixel exact and reject larger changes.
  let noisyPixels = 0
  for (let pixel = 0; pixel < before.length; pixel += 4) {
    let changed = false
    for (let channel = 0; channel < 4; channel++) {
      const difference = Math.abs(before[pixel + channel] - after[pixel + channel])
      if (difference > 5) return false
      changed ||= difference > 0
    }
    if (changed && ++noisyPixels > 1) return false
  }
  return true
}

export async function assertStablePaint(page, row, run) {
  const viewport = page.viewportSize()
  assert.ok(viewport, 'paint capture requires a fixed viewport')
  const deviceScaleFactor = await page.evaluate(() => devicePixelRatio)
  const box = await row.boundingBox()
  const cdp = await page.context().newCDPSession(page)
  let region
  let frameSize
  const assertScale = async () =>
    assert.equal(
      await page.evaluate(() => devicePixelRatio),
      deviceScaleFactor,
      'paint capture preserves the emulated display scale',
    )

  // CDP's clipped capture changes viewport emulation and rasterization. Read the
  // complete frame without settling layout, then crop its decoded pixels instead.
  const screenshot = async () => {
    const frame = PNG.sync.read(
      Buffer.from((await cdp.send('Page.captureScreenshot')).data, 'base64'),
    )
    if (!region) {
      const scaleX = frame.width / viewport.width
      const scaleY = frame.height / viewport.height
      region = {
        x: Math.ceil(box.x * scaleX),
        y: Math.ceil(box.y * scaleY),
        width: Math.floor(box.width * scaleX) - 1,
        height: Math.min(Math.floor(60 * scaleY), Math.floor(box.height * scaleY) - 1),
      }
      assert.ok(region.width > 0 && region.height > 0, 'the measured region has pixels')
      assert.ok(region.x >= 0 && region.y >= 0, 'the measured region is visible')
      assert.ok(region.x + region.width <= frame.width, 'the region fits the frame width')
      assert.ok(region.y + region.height <= frame.height, 'the region fits the frame height')
      frameSize = [frame.width, frame.height]
    }
    assert.deepEqual([frame.width, frame.height], frameSize, 'the capture viewport stays fixed')
    const data = Buffer.alloc(region.width * region.height * 4)
    for (let y = 0; y < region.height; y++) {
      const start = ((region.y + y) * frame.width + region.x) * 4
      frame.data.copy(data, y * region.width * 4, start, start + region.width * 4)
    }
    return data
  }

  try {
    let before = await screenshot()
    let quietFrames = 0
    for (let i = 0; i < 20 && quietFrames < 3; i++) {
      const next = await screenshot()
      quietFrames = samePaint(before, next) ? quietFrames + 1 : 0
      before = next
    }
    assert.equal(quietFrames, 3, 'the initial artwork reached a quiet paint')
    await assertScale()

    let running = true
    let mismatch
    const pixels = (async () => {
      while (running) {
        const after = await screenshot()
        if (!samePaint(before, after)) mismatch ??= after
      }
    })()
    const action = run().finally(() => {
      running = false
    })
    const [result] = await Promise.all([action, pixels])
    await assertScale()
    if (mismatch) {
      const directory = await mkdtemp(join(tmpdir(), 'twigchat-scroll-failure-'))
      const encode = (data) => PNG.sync.write({ width: region.width, height: region.height, data })
      await writeFile(join(directory, 'before.png'), encode(before))
      await writeFile(join(directory, 'during.png'), encode(mismatch))
      assert.fail(`stationary message pixels changed, captures: ${directory}`)
    }
    return result
  } finally {
    await cdp.detach()
    await assertScale()
  }
}
