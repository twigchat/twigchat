import { expect, test } from 'vitest'
import entryHtml from '../../index.html?raw'
import tauriConfig from '../../src-tauri/tauri.conf.json'
import './tokens.css'

test('the native window and the HTML start with the design system canvas color', () => {
  const canvas = getComputedStyle(document.documentElement)
    .getPropertyValue('--color-canvas')
    .trim()
  const entry = new DOMParser().parseFromString(entryHtml, 'text/html')
  const mainWindow = tauriConfig.app.windows.find((window) => window.label === 'main')

  expect(canvas).not.toBe('')
  expect(mainWindow?.backgroundColor).toBe(canvas)
  expect(entry.querySelector('meta[name="theme-color"]')?.getAttribute('content')).toBe(canvas)
})
