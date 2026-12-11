import { execFileSync } from 'node:child_process'
import { appendFileSync, readFileSync } from 'node:fs'

// Used by the unfiltered push dispatcher, PR checks and desktop commit analysis.
export const appPaths = {
  desktop: [
    'apps/desktop/**',
    'data/**',
    'scripts/**',
    '.cargo/**',
    '.nvmrc',
    'package.json',
    'pnpm-lock.yaml',
    'pnpm-workspace.yaml',
    'turbo.json',
    'rust-toolchain.toml',
    'release.config.mjs',
    '.github/workflows/checks.yml',
    '.github/workflows/release.yml',
  ],
  page: ['apps/page/**', '.nvmrc', '.github/workflows/page.yml'],
  worker: ['apps/server/**', '.nvmrc', '.github/workflows/kick-auth.yml'],
}

export function affectedApps(files) {
  return Object.fromEntries(
    Object.entries(appPaths).map(([app, paths]) => [
      app,
      files.some((file) =>
        paths.some((path) =>
          path.endsWith('/**') ? file.startsWith(path.slice(0, -2)) : file === path,
        ),
      ),
    ]),
  )
}

function gitFiles(args, cwd) {
  return execFileSync('git', args, { cwd, encoding: 'utf8', maxBuffer: 16 * 1024 * 1024 })
    .split('\0')
    .filter(Boolean)
}

export function changedFiles(event, cwd) {
  if (event.pull_request) {
    return gitFiles(
      [
        'diff',
        '--name-only',
        '--no-renames',
        '-z',
        `${event.pull_request.base.sha}...${event.pull_request.head.sha}`,
        '--',
      ],
      cwd,
    )
  }
  if (!event.before || /^0+$/.test(event.before)) {
    return gitFiles(['ls-tree', '-r', '--name-only', '-z', event.after, '--'], cwd)
  }
  // A force-pushed old tip may no longer be reachable in the checkout.
  // Fetch that exact object, or fail visibly rather than guessing app boundaries.
  try {
    execFileSync('git', ['cat-file', '-e', `${event.before}^{commit}`], { cwd, stdio: 'pipe' })
  } catch {
    execFileSync('git', ['fetch', '--no-tags', 'origin', event.before], { cwd, stdio: 'pipe' })
  }
  return gitFiles(
    ['diff', '--name-only', '--no-renames', '-z', event.before, event.after, '--'],
    cwd,
  )
}

export function commitFiles(hash, cwd) {
  return gitFiles(
    [
      'diff-tree',
      '--root',
      '--no-commit-id',
      '--name-only',
      '--no-renames',
      '-z',
      '-r',
      '--diff-merges=first-parent',
      hash,
      '--',
    ],
    cwd,
  )
}

if (import.meta.main) {
  const event = JSON.parse(readFileSync(process.env.GITHUB_EVENT_PATH, 'utf8'))
  const affected = affectedApps(changedFiles(event))
  for (const [app, changed] of Object.entries(affected)) {
    appendFileSync(process.env.GITHUB_OUTPUT, `${app}=${changed}\n`)
  }
  console.log(affected)
}
