import { mkdtempDisposable } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { chromium } from 'playwright-core'
import { build, preview } from 'vite'

export async function startReplay() {
  const output = await mkdtempDisposable(join(tmpdir(), 'twigchat-layout-'))
  const outDir = output.path

  await build({
    logLevel: 'error',
    build: { outDir },
    plugins: [
      {
        name: 'desktop-chat-replay',
        transformIndexHtml: {
          order: 'pre',
          handler: (html) => html.replace('/src/main.ts', '/scripts/layout/desktop.mjs'),
        },
      },
    ],
  })
  const server = await preview({
    logLevel: 'error',
    build: { outDir },
    preview: { host: '127.0.0.1', port: 0 },
  })
  const executablePath = process.env.TWIGCHAT_BROWSER_PATH

  try {
    const browser = await chromium.launch({
      ...(executablePath ? { executablePath } : { channel: 'msedge' }),
      ignoreDefaultArgs: ['--hide-scrollbars'],
    })
    return {
      browser,
      url: server.resolvedUrls.local[0],
      async close() {
        try {
          await browser.close()
        } finally {
          await server.close()
          await output.remove()
        }
      },
    }
  } catch (cause) {
    await server.close()
    await output.remove()
    throw new Error(
      'Could not start the layout test browser. Install Microsoft Edge or set TWIGCHAT_BROWSER_PATH to an installed Chromium executable.',
      { cause },
    )
  }
}
