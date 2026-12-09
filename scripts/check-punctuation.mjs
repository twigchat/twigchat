import { spawnSync } from 'node:child_process'

const check = spawnSync(
  'git',
  [
    'grep',
    '--untracked',
    '-Il',
    '-F',
    '-e',
    '\u00B7',
    '-e',
    '\u2014',
    '-e',
    '\u2019',
    '--',
    '.',
    ':(exclude).pnpm-store/**',
  ],
  { cwd: new URL('../', import.meta.url), encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] },
)

if (check.error) throw check.error

if (check.status === 0) {
  console.error(
    `Replace middle dots (U+00B7) and em dashes (U+2014), and use straight apostrophes (U+0027) in these files.\n${check.stdout.trim()}`,
  )
}

// Git grep returns 1 when no files match.
process.exitCode = check.status === 1 ? 0 : 1
