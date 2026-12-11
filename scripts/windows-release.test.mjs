import assert from 'node:assert/strict'
import { mkdtempSync, mkdirSync, writeFileSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve, sep } from 'node:path'
import { createRequire } from 'node:module'
import { pathToFileURL } from 'node:url'
import { test } from 'node:test'
import { commitRules } from '../release.config.mjs'
import { setBuildVersion, updateManifest, verifyConditions } from './windows-release.mjs'

const requireRelease = createRequire(import.meta.resolve('semantic-release'))
const { analyzeCommits } = await import(
  pathToFileURL(requireRelease.resolve('@semantic-release/commit-analyzer'))
)
const logger = { log() {} }

test('release dry runs do not need signing credentials or resume publication', () => {
  assert.doesNotThrow(() => verifyConditions({}, { options: { dryRun: true } }))
})

test('desktop release versions follow the strongest relevant change', async () => {
  for (const [messages, expected] of [
    [['fix: recover a connection'], 'patch'],
    [['docs: clarify the guide'], 'patch'],
    [['Improve app'], 'patch'],
    [['fix: correct a typo', 'feat: add account switching'], 'minor'],
    [['feat!: change saved workspace format'], 'major'],
    [['fix: revise storage\n\nBREAKING CHANGE: the old format is unsupported'], 'major'],
  ]) {
    assert.equal(
      await analyzeCommits(commitRules, {
        cwd: process.cwd(),
        commits: messages.map((message) => ({ message })),
        logger,
      }),
      expected,
    )
  }
})

test('the app metadata and native lockfile receive the same release version', () => {
  const directory = mkdtempSync(join(tmpdir(), 'twigchat-release-'))
  try {
    const native = join(directory, 'apps/desktop/src-tauri')
    mkdirSync(native, { recursive: true })
    writeFileSync(
      join(directory, 'apps/desktop/package.json'),
      JSON.stringify({ name: '@twigchat/desktop', version: '1.0.0' }),
    )
    writeFileSync(
      join(native, 'Cargo.toml'),
      '[package]\nname = "twigchat"\nversion = "1.0.0"\nedition = "2024"\n',
    )
    writeFileSync(
      join(native, 'Cargo.lock'),
      '[[package]]\nname = "other"\nversion = "9.0.0"\n\n[[package]]\nname = "twigchat"\nversion = "1.0.0"\n',
    )
    setBuildVersion(directory, '2.3.4')
    assert.equal(
      JSON.parse(readFileSync(join(directory, 'apps/desktop/package.json'))).version,
      '2.3.4',
    )
    assert.match(readFileSync(join(native, 'Cargo.toml'), 'utf8'), /version = "2\.3\.4"/)
    assert.match(
      readFileSync(join(native, 'Cargo.lock'), 'utf8'),
      /name = "other"\nversion = "9\.0\.0"/,
    )
    assert.match(
      readFileSync(join(native, 'Cargo.lock'), 'utf8'),
      /name = "twigchat"\nversion = "2\.3\.4"/,
    )
  } finally {
    assert(resolve(directory).startsWith(resolve(tmpdir()) + sep))
    rmSync(directory, { recursive: true, force: true })
  }
})

test('the updater manifest references the matching signed Windows release', () => {
  const manifest = updateManifest(
    'twigchat/twigchat',
    '1.2.3',
    ' signature\n',
    '2026-12-09T12:00:00Z',
  )
  assert.equal(manifest.version, '1.2.3')
  assert.deepEqual(manifest.platforms, {
    'windows-x86_64': {
      url: 'https://github.com/twigchat/twigchat/releases/download/v1.2.3/Twigchat_1.2.3_x64-setup.exe',
      signature: 'signature',
    },
  })
  assert.throws(() => updateManifest('../private', '1.0.0', 'signature'))
  assert.throws(() => updateManifest('twigchat/twigchat', '1.0.0', ''))
  assert.throws(() => updateManifest('twigchat/twigchat', '1.0.0/elsewhere', 'signature'))
})
