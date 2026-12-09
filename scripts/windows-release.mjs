import { execFileSync } from 'node:child_process'
import { readFileSync, writeFileSync, existsSync, copyFileSync } from 'node:fs'
import { resolve, join } from 'node:path'

export function releaseFiles(root, version) {
  if (!/^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.test(version))
    throw new Error('Expected a stable semantic version.')
  const bundle = join(root, 'apps/desktop/src-tauri/target/release/bundle/nsis')
  const name = `Twigchat_${version}_x64-setup.exe`
  return { bundle, installer: join(bundle, name), signature: join(bundle, name + '.sig') }
}

export function setBuildVersion(root, version) {
  releaseFiles(root, version)
  const packagePath = join(root, 'apps/desktop/package.json')
  const metadata = JSON.parse(readFileSync(packagePath, 'utf8'))
  metadata.version = version
  writeFileSync(packagePath, JSON.stringify(metadata, null, 2) + '\n')
  for (const [file, pattern] of [
    ['Cargo.toml', /(^\[package\]\r?\nname = "twigchat"\r?\nversion = ")[^"]+("(?:\r?\n))/m],
    ['Cargo.lock', /(^\[\[package\]\]\r?\nname = "twigchat"\r?\nversion = ")[^"]+("(?:\r?\n))/m],
  ]) {
    const target = join(root, 'apps/desktop/src-tauri', file)
    const text = readFileSync(target, 'utf8')
    if (!pattern.test(text)) throw new Error(`Could not locate Twigchat's version in ${file}.`)
    writeFileSync(target, text.replace(pattern, `$1${version}$2`))
  }
}

export function updateManifest(repository, version, signature, publishedAt) {
  if (!/^[a-z\d][a-z\d-]*\/[a-z\d][\w.-]*$/i.test(repository))
    throw new Error('Invalid GitHub repository.')
  releaseFiles('.', version)
  if (!signature.trim()) throw new Error('The Windows updater signature is missing.')
  return {
    version,
    pub_date: publishedAt,
    platforms: {
      'windows-x86_64': {
        url: `https://github.com/${repository}/releases/download/v${version}/Twigchat_${version}_x64-setup.exe`,
        signature: signature.trim(),
      },
    },
  }
}

function command(program, args, cwd) {
  return execFileSync(program, args, { cwd, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] })
}

export function verifyConditions(_config, context) {
  if (context.options?.dryRun) return
  if (process.platform !== 'win32') throw new Error('Windows releases require a Windows runner.')
  if (!process.env.TAURI_SIGNING_PRIVATE_KEY)
    throw new Error('Configure TAURI_SIGNING_PRIVATE_KEY in GitHub Actions secrets.')
  if (!process.env.GH_TOKEN && !process.env.GITHUB_TOKEN)
    throw new Error('The release job needs its GitHub token.')
  if (!process.env.GITHUB_REPOSITORY) throw new Error('The GitHub repository is missing.')
  let tag
  try {
    tag = command(
      'git',
      ['describe', '--tags', '--exact-match', '--match', 'v[1-9]*', 'HEAD'],
      context.cwd,
    ).trim()
  } catch {
    return
  }
  if (!/^v\d+\.\d+\.\d+$/.test(tag)) return
  let existing
  try {
    existing = JSON.parse(
      command(
        'gh',
        ['release', 'view', tag, '--repo', process.env.GITHUB_REPOSITORY, '--json', 'isDraft,body'],
        context.cwd,
      ),
    )
  } catch (error) {
    if (!/not found|HTTP 404/i.test(String(error.stderr))) throw error
  }
  if (existing && !existing.isDraft) return
  const retry = {
    ...context,
    nextRelease: {
      version: tag.slice(1),
      gitTag: tag,
      notes: existing?.body ?? `Windows release ${tag}`,
    },
  }
  prepare(_config, retry)
  publish(_config, retry)
}

export function prepare(_config, { cwd, nextRelease }) {
  const root = resolve(cwd)
  setBuildVersion(root, nextRelease.version)
  execFileSync(
    'cmd.exe',
    [
      '/d',
      '/s',
      '/c',
      'pnpm --filter @twigchat/desktop exec tauri build --config src-tauri/tauri.release.conf.json',
    ],
    { cwd: root, stdio: 'inherit' },
  )
  const files = releaseFiles(root, nextRelease.version)
  if (!existsSync(files.installer)) throw new Error('The Windows installer was not built.')
  copyFileSync(files.installer, join(files.bundle, 'Twigchat-setup.exe'))
  const manifest = updateManifest(
    process.env.GITHUB_REPOSITORY,
    nextRelease.version,
    readFileSync(files.signature, 'utf8'),
    new Date().toISOString(),
  )
  writeFileSync(join(files.bundle, 'latest.json'), JSON.stringify(manifest, null, 2) + '\n')
  writeFileSync(join(files.bundle, 'release-notes.md'), nextRelease.notes ?? '')
}

export function publish(_config, { cwd, nextRelease }) {
  const root = resolve(cwd)
  const files = releaseFiles(root, nextRelease.version)
  const repo = process.env.GITHUB_REPOSITORY
  const args = ['--repo', repo]
  let draft
  try {
    draft = JSON.parse(
      command('gh', ['release', 'view', nextRelease.gitTag, '--json', 'isDraft', ...args], root),
    )
  } catch (error) {
    if (!/not found|HTTP 404/i.test(String(error.stderr))) throw error
  }
  if (draft && !draft.isDraft) throw new Error('This version is already published.')
  if (!draft) {
    command(
      'gh',
      [
        'release',
        'create',
        nextRelease.gitTag,
        '--verify-tag',
        '--draft',
        '--title',
        nextRelease.gitTag,
        '--notes-file',
        join(files.bundle, 'release-notes.md'),
        ...args,
      ],
      root,
    )
  }
  command(
    'gh',
    [
      'release',
      'upload',
      nextRelease.gitTag,
      files.installer,
      files.signature,
      join(files.bundle, 'Twigchat-setup.exe'),
      join(files.bundle, 'latest.json'),
      '--clobber',
      ...args,
    ],
    root,
  )
  command('gh', ['release', 'edit', nextRelease.gitTag, '--draft=false', '--latest', ...args], root)
  return {
    name: nextRelease.gitTag,
    url: `https://github.com/${repo}/releases/tag/${nextRelease.gitTag}`,
  }
}
