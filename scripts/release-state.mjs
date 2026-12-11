import { execFileSync, spawnSync } from 'node:child_process'
import { appendFileSync } from 'node:fs'
import { affectedApps } from './app-changes.mjs'

export function git(cwd, ...args) {
  return execFileSync('git', args, {
    cwd,
    encoding: 'utf8',
    stdio: 'pipe',
    maxBuffer: 16 * 1024 * 1024,
  }).trim()
}

export function commitAt(cwd, ref) {
  return git(cwd, 'rev-parse', '--verify', '--end-of-options', `${ref}^{commit}`)
}

export function stableTags(cwd, mergedInto) {
  return git(
    cwd,
    'tag',
    '--list',
    'v*',
    '--sort=-version:refname',
    ...(mergedInto ? ['--merged', mergedInto] : []),
  )
    .split('\n')
    .filter((tag) => /^v[1-9]\d*\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.test(tag))
}

export function releaseHistory(cwd, revision, lookup = githubRelease) {
  const all = stableTags(cwd)
  const reachable = stableTags(cwd, revision)
  const included = new Set(reachable)
  for (const tag of all) {
    if (included.has(tag)) continue
    const release = lookup(cwd, tag)
    if (release && !release.isDraft)
      throw new Error(
        'A published Windows version is on a different history. Refusing to rewrite release history.',
      )
    // Keep an unpublished orphan's version reserved, but never recover its removed source.
  }
  return { all, reachable }
}

export function isAncestor(cwd, older, newer) {
  const result = spawnSync('git', ['merge-base', '--is-ancestor', older, newer], {
    cwd,
    encoding: 'utf8',
  })
  if (result.error) throw result.error
  if (result.status > 1 || result.status === null)
    throw new Error(result.stderr || 'Could not compare release ancestry.')
  return result.status === 0
}

export function currentMain(cwd) {
  git(cwd, 'fetch', '--no-tags', 'origin', '+refs/heads/main:refs/remotes/origin/main')
  return commitAt(cwd, 'refs/remotes/origin/main')
}

export function requireOnMain(cwd, revision) {
  const main = currentMain(cwd)
  if (!isAncestor(cwd, revision, main))
    throw new Error('The verified Windows revision was removed from main. Refusing publication.')
  return main
}

export function githubRelease(cwd, tag) {
  try {
    return JSON.parse(
      execFileSync(
        'gh',
        ['release', 'view', tag, '--repo', process.env.GITHUB_REPOSITORY, '--json', 'isDraft,body'],
        { cwd, encoding: 'utf8', stdio: 'pipe' },
      ),
    )
  } catch (error) {
    if (/not found|HTTP 404/i.test(String(error.stderr))) return null
    throw error
  }
}

export function planWindowsRelease(cwd, { manual = false, lookup = githubRelease } = {}) {
  // Detectors and manual requests can arrive out of order. Each app-lock holder
  // catches up to current main before Windows checks.
  const revision = currentMain(cwd)
  const tag = releaseHistory(cwd, revision, lookup).reachable[0]
  if (!tag) return { revision, recovery_tag: '', skip: false }
  const tagged = commitAt(cwd, tag)
  const release = lookup(cwd, tag)
  if (release && !release.isDraft) {
    return { revision, recovery_tag: '', skip: revision === tagged }
  }
  const desktopChanged = affectedApps(
    git(cwd, 'diff', '--name-only', '--no-renames', '-z', tagged, revision, '--').split('\0'),
  ).desktop
  if (manual || !desktopChanged) return { revision: tagged, recovery_tag: tag, skip: false }
  return { revision, recovery_tag: '', skip: false }
}

if (import.meta.main) {
  const plan = planWindowsRelease(process.cwd(), {
    manual: process.env.GITHUB_EVENT_NAME === 'workflow_dispatch',
  })
  // Capture the same main snapshot for delivery tooling, including when source recovery uses an older tag.
  plan.delivery_revision = commitAt(process.cwd(), 'refs/remotes/origin/main')
  for (const [name, value] of Object.entries(plan)) {
    appendFileSync(process.env.GITHUB_OUTPUT, `${name}=${value}\n`)
  }
  console.log(plan)
}
