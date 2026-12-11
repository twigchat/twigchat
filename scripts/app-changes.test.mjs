import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join, resolve, sep } from 'node:path'
import { test } from 'node:test'
import { affectedApps, changedFiles, commitFiles } from './app-changes.mjs'

test('each combination of app changes selects only those apps', () => {
  const examples = {
    desktop: 'apps/desktop/src/App.vue',
    page: 'apps/page/src/index.html',
    worker: 'apps/server/worker.js',
  }
  for (let mask = 0; mask < 8; mask++) {
    const expected = Object.fromEntries(
      Object.keys(examples).map((app, index) => [app, Boolean(mask & (1 << index))]),
    )
    const files = Object.entries(examples)
      .filter(([app]) => expected[app])
      .map(([, file]) => file)
    assert.deepEqual(affectedApps([...files, 'PROJECT.md', 'docs/releases.md']), expected)
  }
})

test('build inputs follow their consumers and unrelated files select no app', () => {
  for (const file of [
    'data/weeb-filter.json',
    '.cargo/config.toml',
    'pnpm-lock.yaml',
    'package.json',
    'rust-toolchain.toml',
    'release.config.mjs',
  ]) {
    assert.deepEqual(affectedApps([file]), { desktop: true, page: false, worker: false }, file)
  }
  assert.deepEqual(affectedApps(['.nvmrc']), { desktop: true, page: true, worker: true })
  assert.deepEqual(
    affectedApps(['README.md', 'apps/page-other/index.html', 'docs/kick-integration.md']),
    {
      desktop: false,
      page: false,
      worker: false,
    },
  )
})

test('all automatic publications pass through the full-diff dispatcher', () => {
  const workflow = (name) =>
    readFileSync(new URL(`../.github/workflows/${name}.yml`, import.meta.url), 'utf8')
  const dispatcher = workflow('publish')
  assert.match(dispatcher, /push:\r?\n    branches: \[main\]/)
  assert.doesNotMatch(dispatcher, /\bpaths(?:-ignore)?:|cancel-in-progress:/)
  assert.match(dispatcher, /fetch-depth: 0/)
  assert.match(dispatcher, /run: node scripts\/app-changes.mjs/)
  for (const [app, name] of Object.entries({
    desktop: 'release',
    page: 'page',
    worker: 'kick-auth',
  })) {
    assert.match(
      dispatcher,
      new RegExp(
        `if: needs.changes.outputs.${app} == 'true'\\r?\\n    uses: ./\\.github/workflows/${name}\\.yml`,
      ),
    )
    assert.match(workflow(name), /  workflow_call:/)
    assert.match(workflow(name), /  workflow_dispatch:/)
    assert.doesNotMatch(workflow(name), /  push:|\bpaths(?:-ignore)?:/)
    assert.match(workflow(name), /group: [^\r\n]*\$\{\{ github.ref \}\}/)
    assert.match(workflow(name), /queue: max/)
  }
  for (const name of ['page', 'kick-auth']) assert.match(workflow(name), /ref: main/)
  const page = workflow('page')
  assert.equal(
    [...page.split(/\r?\njobs:\r?\n/)[1].matchAll(/^  \w+:\r?$/gm)].length,
    1,
    'Pages builds and deploys in one rerunnable job',
  )
  assert.match(page, /name: github-pages-\$\{\{ github.run_attempt \}\}/)
  assert.match(page, /artifact_name: github-pages-\$\{\{ github.run_attempt \}\}/)
  const release = workflow('release')
  assert.match(release, /revision: \$\{\{ needs.plan.outputs.revision \}\}/)
  assert.match(release, /ref: \$\{\{ needs.plan.outputs.revision \}\}/)
  assert.match(release, /ref: \$\{\{ needs.plan.outputs.delivery_revision \}\}/)
  assert.match(release, /TWIGCHAT_RELEASE_REVISION: \$\{\{ needs.plan.outputs.revision \}\}/)
  assert.match(release, /path: \.release-source/)
  assert.match(
    release,
    /run: node \.\.\/scripts\/publish-windows.mjs\r?\n        working-directory: \.release-source/,
  )
  assert.match(workflow('checks'), /ref: \$\{\{ inputs.revision \|\| github.sha \}\}/)
})

test('files beyond native filter limits are still classified from the actual Git range', (t) => {
  const directory = mkdtempSync(join(tmpdir(), 'twigchat-large-push-'))
  t.after(() => {
    assert(resolve(directory).startsWith(resolve(tmpdir()) + sep))
    rmSync(directory, { recursive: true, force: true })
  })
  const git = (...args) =>
    execFileSync('git', args, { cwd: directory, encoding: 'utf8', stdio: 'pipe' }).trim()
  git('init', '-b', 'main')
  git('config', 'user.name', 'Fixture')
  git('config', 'user.email', 'fixture@example.org')
  writeFileSync(join(directory, 'README.md'), 'Fixture\n')
  git('add', '.')
  git('commit', '-m', 'docs: initialize')
  const before = git('rev-parse', 'HEAD')
  mkdirSync(join(directory, 'aaa-docs'))
  for (let index = 0; index < 3100; index++)
    writeFileSync(join(directory, 'aaa-docs', `${index}.md`), 'Fixture\n')
  mkdirSync(join(directory, 'apps/server'), { recursive: true })
  writeFileSync(join(directory, 'apps/server/worker.js'), 'Fixture\n')
  git('add', '.')
  git('commit', '-m', 'fix: worker and documentation')
  const files = changedFiles({ before, after: 'HEAD', size: 1001, commits: [] }, directory)
  assert.equal(files.length, 3101)
  assert.equal(files.at(-1), 'apps/server/worker.js')
  assert.deepEqual(affectedApps(files), { desktop: false, page: false, worker: true })
})

test('git ranges include every pushed change and both sides of moves between apps', (t) => {
  const directory = mkdtempSync(join(tmpdir(), 'twigchat-app-changes-'))
  t.after(() => {
    assert(resolve(directory).startsWith(resolve(tmpdir()) + sep))
    rmSync(directory, { recursive: true, force: true })
  })
  const git = (...args) =>
    execFileSync('git', args, { cwd: directory, encoding: 'utf8', stdio: 'pipe' }).trim()
  const commit = (file, message) => {
    mkdirSync(dirname(join(directory, file)), { recursive: true })
    writeFileSync(join(directory, file), `${message}\n`)
    git('add', '.')
    git('commit', '-m', message)
    return git('rev-parse', 'HEAD')
  }
  git('init', '-b', 'main')
  git('config', 'user.name', 'Fixture')
  git('config', 'user.email', 'fixture@example.org')
  const base = commit('README.md', 'docs: initialize')
  commit('apps/page/shared.txt', 'fix: page copy')
  const head = commit('apps/server/worker.js', 'fix: worker')
  assert.deepEqual(affectedApps(changedFiles({ before: base, after: head }, directory)), {
    desktop: false,
    page: true,
    worker: true,
  })
  git('switch', '-c', 'feature', base)
  const feature = commit('apps/desktop/src/chat.ts', 'fix: reader')
  assert.deepEqual(
    changedFiles({ pull_request: { base: { sha: head }, head: { sha: feature } } }, directory),
    ['apps/desktop/src/chat.ts'],
  )
  git('switch', 'main')
  git('mv', 'apps/page/shared.txt', 'apps/server/shared.txt')
  git('commit', '-m', 'refactor: move a file')
  assert.deepEqual(affectedApps(commitFiles(git('rev-parse', 'HEAD'), directory)), {
    desktop: false,
    page: true,
    worker: true,
  })
  git('merge', '--no-ff', 'feature', '-m', 'fix: integrate the reader')
  assert.deepEqual(commitFiles(git('rev-parse', 'HEAD'), directory), ['apps/desktop/src/chat.ts'])
  assert.deepEqual(
    affectedApps(changedFiles({ before: '0'.repeat(40), after: 'HEAD' }, directory)),
    {
      desktop: true,
      page: false,
      worker: true,
    },
  )
  assert.deepEqual(commitFiles(base, directory), ['README.md'])
})
