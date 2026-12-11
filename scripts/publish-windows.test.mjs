import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { mkdtempSync, mkdirSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join, resolve, sep } from 'node:path'
import { test } from 'node:test'
import { planWindowsRelease } from './release-state.mjs'
import { publishWindows } from './publish-windows.mjs'
import { publish as uploadWindows } from './windows-release.mjs'

function fixture(t) {
  const directory = mkdtempSync(join(tmpdir(), 'twigchat-publish-'))
  t.after(() => {
    assert(resolve(directory).startsWith(resolve(tmpdir()) + sep))
    rmSync(directory, { recursive: true, force: true })
  })
  const cwd = join(directory, 'checkout')
  const bare = join(directory, 'origin.git')
  mkdirSync(cwd)
  const gitAt = (where, ...args) =>
    execFileSync('git', args, { cwd: where, encoding: 'utf8', stdio: 'pipe' }).trim()
  const git = (...args) => gitAt(cwd, ...args)
  gitAt(directory, 'init', '--bare', '--initial-branch=main', bare)
  git('init', '-b', 'main')
  git('config', 'user.name', 'Fixture')
  git('config', 'user.email', 'fixture@example.org')
  git('remote', 'add', 'origin', bare)
  const change = (file, message, where = cwd) => {
    mkdirSync(dirname(join(where, file)), { recursive: true })
    writeFileSync(join(where, file), `${message}\n`)
    gitAt(where, 'add', file)
    gitAt(where, 'commit', '-m', message)
    gitAt(where, 'push', '-u', 'origin', 'main')
    return gitAt(where, 'rev-parse', 'HEAD')
  }
  const initial = change('apps/desktop/app.txt', 'feat: initial desktop')
  const releases = new Map()
  const builds = []
  const effects = {
    lookup: (_cwd, tag) => releases.get(tag) ?? null,
    build: ({ nextRelease }) =>
      builds.push({ ...nextRelease, builtFrom: git('rev-parse', 'HEAD') }),
    upload: ({ nextRelease }) =>
      releases.set(nextRelease.gitTag, { isDraft: false, body: nextRelease.notes }),
    logger: { log() {} },
  }
  const run = (extra = {}, overrides = {}) =>
    publishWindows(
      { cwd, revision: git('rev-parse', 'HEAD'), repository: 'fixture/twigchat', ...extra },
      { ...effects, ...overrides },
    )
  const baseline = () => {
    git('tag', 'v1.0.0', initial)
    git('push', 'origin', 'refs/tags/v1.0.0')
    releases.set('v1.0.0', { isDraft: false, body: 'Initial desktop' })
  }
  return { cwd, bare, directory, git, gitAt, change, releases, builds, effects, run, baseline }
}

function rewriteMain(f) {
  const other = join(f.directory, 'replacement-main')
  f.gitAt(f.directory, 'clone', f.bare, other)
  f.gitAt(other, 'config', 'user.name', 'Fixture')
  f.gitAt(other, 'config', 'user.email', 'fixture@example.org')
  f.gitAt(other, 'reset', '--hard', 'v1.0.0')
  writeFileSync(join(other, 'apps/desktop/app.txt'), 'Replacement desktop history\n')
  f.gitAt(other, 'add', '.')
  f.gitAt(other, 'commit', '-m', 'fix: replacement desktop source')
  f.gitAt(other, 'push', '--force', 'origin', 'main')
  return f.gitAt(other, 'rev-parse', 'HEAD')
}

test('immutable publication starts at 1.0.0 and versions only desktop commits', async (t) => {
  const f = fixture(t)
  assert.equal((await f.run()).version, '1.0.0')
  f.change('apps/page/index.html', 'feat!: incompatible website')
  f.change('apps/server/worker.js', 'feat!: incompatible worker')
  f.change('README.md', 'docs: clarify the repository')
  assert.equal((await f.run()).status, 'no-changes')
  assert.equal(f.builds.length, 1)
  for (const [message, version] of [
    ['fix: recover a reader', '1.0.1'],
    ['feat: add a viewer tool', '1.1.0'],
    ['feat!: revise the storage contract', '2.0.0'],
  ]) {
    const revision = f.change('apps/desktop/app.txt', message)
    const result = await f.run()
    assert.equal(result.version, version)
    assert.doesNotMatch(
      result.notes,
      /incompatible website|incompatible worker|clarify the repository/,
    )
    assert.equal(f.gitAt(f.bare, 'rev-parse', `v${version}`), revision)
  }
})

test('an unrelated push before checks finish and another during build cannot strand a release', async (t) => {
  const f = fixture(t)
  f.baseline()
  const verified = f.change('apps/desktop/app.txt', 'fix: desktop awaiting Windows checks')
  const other = join(f.directory, 'another-push')
  f.gitAt(f.directory, 'clone', f.bare, other)
  f.gitAt(other, 'config', 'user.name', 'Fixture')
  f.gitAt(other, 'config', 'user.email', 'fixture@example.org')
  f.change('apps/page/index.html', 'docs: website copy during checks', other)
  let latest
  const result = await f.run(
    { revision: verified },
    {
      build: (context) => {
        f.effects.build(context)
        latest = f.change('apps/server/worker.js', 'fix: Worker during installer build', other)
      },
    },
  )
  assert.equal(result.status, 'published')
  assert.equal(result.version, '1.0.1')
  assert.equal(f.builds[0].builtFrom, verified)
  assert.equal(f.gitAt(f.bare, 'rev-parse', 'v1.0.1'), verified)
  assert.equal(f.gitAt(f.bare, 'rev-parse', 'main'), latest)
  assert.equal(f.releases.get('v1.0.1').isDraft, false)
})

test('a delayed older dispatcher catches up to newer desktop code under the app lock', async (t) => {
  const f = fixture(t)
  f.baseline()
  const older = f.change('apps/desktop/app.txt', 'fix: older queued desktop')
  const newest = f.change('apps/desktop/app.txt', 'feat: newest queued desktop')
  // The older B run may replace pending C, or arrive after C finished.
  f.git('checkout', '--detach', older)
  const plan = planWindowsRelease(f.cwd, { lookup: f.effects.lookup })
  assert.deepEqual(plan, { revision: newest, recovery_tag: '', skip: false })
  f.git('checkout', '--detach', plan.revision)
  assert.equal((await f.run({ revision: plan.revision })).version, '1.1.0')
  assert.equal(f.gitAt(f.bare, 'rev-parse', 'v1.1.0'), newest)
  f.git('checkout', '--detach', older)
  assert.equal(planWindowsRelease(f.cwd, { lookup: f.effects.lookup }).skip, true)
  assert.equal(f.builds.length, 1)
})

test('a force push removing the checked source during build prevents tagging and upload', async (t) => {
  const f = fixture(t)
  f.baseline()
  f.change('apps/desktop/app.txt', 'fix: discarded desktop update')
  const other = join(f.directory, 'rewrite-main')
  f.gitAt(f.directory, 'clone', f.bare, other)
  f.gitAt(other, 'config', 'user.name', 'Fixture')
  f.gitAt(other, 'config', 'user.email', 'fixture@example.org')
  await assert.rejects(
    f.run(
      {},
      {
        build: (context) => {
          f.effects.build(context)
          f.gitAt(other, 'reset', '--hard', 'v1.0.0')
          writeFileSync(join(other, 'apps/desktop/app.txt'), 'Replacement desktop history\n')
          f.gitAt(other, 'add', '.')
          f.gitAt(other, 'commit', '-m', 'fix: replace main without the discarded fix')
          f.gitAt(other, 'push', '--force', 'origin', 'main')
        },
      },
    ),
    /removed from main/,
  )
  assert.equal(f.gitAt(f.bare, 'tag', '--list'), 'v1.0.0')
  assert.equal(f.releases.size, 1)
  // Even if this discarded event replaces a pending replacement event, the next
  // plan takes current main and checks that source, rather than losing its update.
  const replacement = planWindowsRelease(f.cwd, { lookup: f.effects.lookup })
  f.git('checkout', '--detach', replacement.revision)
  assert.equal((await f.run()).version, '1.0.1')
  assert.equal(f.gitAt(f.bare, 'rev-parse', 'v1.0.1'), replacement.revision)
})

for (const stage of ['tag push', 'asset upload']) {
  test(`a rewrite during ${stage} keeps its orphan version reserved without blocking replacement publication`, async (t) => {
    const f = fixture(t)
    f.baseline()
    f.change('apps/desktop/app.txt', 'fix: discarded tagged source')
    let replacement
    let promoted = false
    const overrides =
      stage === 'tag push'
        ? {
            pushTag: (tag) => {
              f.git('push', 'origin', `refs/tags/${tag}`)
              replacement = rewriteMain(f)
            },
          }
        : {
            upload: (context) =>
              uploadWindows({}, context, {
                repository: 'fixture/twigchat',
                run: (_program, args) => {
                  if (args[1] === 'view') return JSON.stringify({ isDraft: true })
                  if (args[1] === 'upload') {
                    f.releases.set(context.nextRelease.gitTag, {
                      isDraft: true,
                      body: context.nextRelease.notes,
                    })
                    replacement = rewriteMain(f)
                  }
                  if (args[1] === 'edit') promoted = true
                  return ''
                },
              }),
          }
    await assert.rejects(f.run({}, overrides), /removed from main/)
    assert.equal(promoted, false)
    assert.equal(f.gitAt(f.bare, 'tag', '--list').split('\n').length, 2)
    const plan = planWindowsRelease(f.cwd, { manual: true, lookup: f.effects.lookup })
    assert.deepEqual(plan, { revision: replacement, recovery_tag: '', skip: false })
    f.git('checkout', '--detach', plan.revision)
    const result = await f.run()
    assert.equal(result.version, '1.0.2')
    assert.doesNotMatch(result.notes, /discarded tagged source/)
    assert.match(result.notes, /replacement desktop source/)
    assert.equal(f.gitAt(f.bare, 'rev-parse', 'v1.0.2'), replacement)
    assert.equal(f.gitAt(f.bare, 'tag', '--list').split('\n').length, 3)
    assert.equal(f.releases.get('v1.0.2').isDraft, false)
  })
}

test('a force push cannot silently rewrite an already published Windows release history', async (t) => {
  const f = fixture(t)
  f.baseline()
  f.change('apps/desktop/app.txt', 'fix: published desktop')
  await f.run()
  const replacement = rewriteMain(f)
  assert.throws(
    () => planWindowsRelease(f.cwd, { lookup: f.effects.lookup }),
    /published Windows version is on a different history/,
  )
  f.git('checkout', '--detach', replacement)
  await assert.rejects(f.run(), /published Windows version is on a different history/)
  assert.equal(f.builds.length, 1)
})

for (const marker of ['[skip release]', '[release skip]']) {
  test(`${marker} retains the former CLI version-selection semantics`, async (t) => {
    const f = fixture(t)
    f.baseline()
    f.change('apps/desktop/app.txt', `feat!: skipped breaking change ${marker}`)
    assert.equal((await f.run()).status, 'no-changes')
    assert.equal(f.builds.length, 0)
    f.change('apps/desktop/app.txt', 'fix: normal desktop correction')
    const result = await f.run()
    assert.equal(result.version, '1.0.1')
    assert.equal(f.builds.length, 1)
  })
}

for (const draft of [false, true]) {
  test(`manual recovery after an unrelated push retains the tagged source and ${draft ? 'saved' : 'regenerated'} notes`, async (t) => {
    const f = fixture(t)
    f.baseline()
    const verified = f.change('apps/desktop/app.txt', 'feat: desktop recovery fixture')
    await assert.rejects(
      f.run(
        {},
        {
          upload: ({ nextRelease }) => {
            if (draft)
              f.releases.set(nextRelease.gitTag, { isDraft: true, body: 'Saved release notes' })
            throw new Error('Simulated upload failure after tagging')
          },
        },
      ),
      /Simulated upload failure/,
    )
    assert.equal(f.gitAt(f.bare, 'rev-parse', 'v1.1.0'), verified)
    f.change('apps/page/index.html', 'feat!: unrelated website after failed upload')
    const plan = planWindowsRelease(f.cwd, { manual: true, lookup: f.effects.lookup })
    assert.deepEqual(plan, { revision: verified, recovery_tag: 'v1.1.0', skip: false })
    // Both Windows checks and publication use the planner's immutable revision.
    f.git('checkout', '--detach', plan.revision)
    const result = await f.run({ revision: plan.revision, recoveryTag: plan.recovery_tag })
    assert.equal(result.status, 'recovered')
    assert.equal(result.version, '1.1.0')
    assert.equal(f.builds.at(-1).builtFrom, verified)
    if (draft) assert.equal(result.notes, 'Saved release notes')
    else assert.match(result.notes, /desktop recovery fixture/)
    assert.doesNotMatch(result.notes, /unrelated website/)
    assert.equal(f.releases.get('v1.1.0').isDraft, false)
    assert.equal(f.git('tag', '--list').split('\n').length, 2)
    assert.equal((await f.run()).status, 'already-published')
    assert.equal(f.builds.length, 2)
  })
}

test('rerunning a failed release job recovers its tag without requiring its planner to rerun', async (t) => {
  const f = fixture(t)
  f.baseline()
  f.change('apps/desktop/app.txt', 'fix: failed release job')
  await assert.rejects(
    f.run(
      {},
      {
        upload: () => {
          throw new Error('Upload failed')
        },
      },
    ),
    /Upload failed/,
  )
  assert.equal((await f.run()).status, 'recovered')
  assert.equal(f.git('tag', '--list').split('\n').length, 2)
})

test('manual recovery selects the old source even after newer desktop commits and keeps lookup errors visible', async (t) => {
  const f = fixture(t)
  f.baseline()
  const failed = f.change('apps/desktop/app.txt', 'fix: previous desktop update')
  await assert.rejects(
    f.run(
      {},
      {
        upload: () => {
          throw new Error('Upload failed')
        },
      },
    ),
    /Upload failed/,
  )
  const newer = f.change('apps/desktop/app.txt', 'feat: newer desktop update')
  const options = { lookup: f.effects.lookup }
  assert.deepEqual(planWindowsRelease(f.cwd, { ...options, manual: true }), {
    revision: failed,
    recovery_tag: 'v1.0.1',
    skip: false,
  })
  assert.deepEqual(planWindowsRelease(f.cwd, options), {
    revision: newer,
    recovery_tag: '',
    skip: false,
  })
  assert.throws(
    () =>
      planWindowsRelease(f.cwd, {
        lookup: () => {
          throw new Error('Permission denied')
        },
      }),
    /Permission denied/,
  )
  const result = await f.run()
  assert.equal(result.version, '1.1.0')
  assert.equal(f.gitAt(f.bare, 'rev-parse', 'v1.1.0'), newer)
})

test('build failures propagate before tagging or uploading', async (t) => {
  const f = fixture(t)
  f.baseline()
  f.change('apps/desktop/app.txt', 'fix: build failure fixture')
  await assert.rejects(
    f.run(
      {},
      {
        build: () => {
          throw new Error('Build failed')
        },
      },
    ),
    /Build failed/,
  )
  assert.equal(f.git('tag', '--list'), 'v1.0.0')
  assert.equal(f.releases.size, 1)
  assert.equal((await f.run()).version, '1.0.1')
})

test('an older queued snapshot cannot publish over a newer tagged Windows version', async (t) => {
  const f = fixture(t)
  f.baseline()
  const old = f.git('rev-parse', 'HEAD')
  f.change('apps/desktop/app.txt', 'fix: newest desktop')
  await f.run()
  f.git('checkout', '--detach', old)
  assert.equal(planWindowsRelease(f.cwd, { lookup: f.effects.lookup }).skip, true)
  assert.equal((await f.run()).status, 'superseded')
  assert.equal(f.builds.length, 1)
})

test('publication refuses an unchecked revision, tracked modifications or a mismatched recovery tag', async (t) => {
  const f = fixture(t)
  f.baseline()
  const old = f.git('rev-parse', 'HEAD')
  f.change('apps/desktop/app.txt', 'fix: checked snapshot')
  await assert.rejects(f.run({ revision: old }), /differs from the verified/)
  await assert.rejects(f.run({ recoveryTag: 'v1.0.0' }), /recovery tag differs/)
  writeFileSync(join(f.cwd, 'apps/desktop/app.txt'), 'Unverified edit\n')
  await assert.rejects(f.run(), /tracked modifications/)
  assert.equal(f.builds.length, 0)
})
