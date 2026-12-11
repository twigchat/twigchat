import { commitRules } from '../release.config.mjs'
import { analyzeCommits, generateNotes } from './desktop-release.mjs'
import {
  commitAt,
  git,
  githubRelease,
  isAncestor,
  releaseHistory,
  requireOnMain,
} from './release-state.mjs'
import { prepare, publish, verifyConditions } from './windows-release.mjs'

export function releaseCommits(cwd, from, to) {
  const fields = git(
    cwd,
    'log',
    '--no-show-signature',
    '--format=%H%x00%B%x00',
    from ? `${from}..${to}` : to,
    '--',
  ).split('\0')
  const commits = []
  for (let index = 0; index + 1 < fields.length; index += 2) {
    commits.push({ hash: fields[index].trim(), message: fields[index + 1].trim() })
  }
  return commits
}

export function nextVersion(previous, type) {
  if (!previous) return '1.0.0'
  const [major, minor, patch] = previous.slice(1).split('.').map(Number)
  if (type === 'major') return `${major + 1}.0.0`
  if (type === 'minor') return `${major}.${minor + 1}.0`
  if (type === 'patch') return `${major}.${minor}.${patch + 1}`
  throw new Error(`Unsupported Windows release type: ${type}`)
}

// Every invocation publishes its checked snapshot, never the moving main tip.
// The workflow's app-specific concurrency group serializes tag allocation and publishing.
export async function publishWindows(
  { cwd, revision, recoveryTag = '', repository },
  {
    lookup = githubRelease,
    build = (context) => prepare({}, context),
    upload = (context) => publish({}, context),
    pushTag = (tag) => git(cwd, 'push', 'origin', `refs/tags/${tag}`),
    logger = console,
  } = {},
) {
  const head = commitAt(cwd, 'HEAD')
  if (head !== revision)
    throw new Error('The release checkout differs from the verified Windows revision.')
  if (git(cwd, 'status', '--porcelain', '--untracked-files=no'))
    throw new Error('The Windows release checkout has tracked modifications.')
  const main = requireOnMain(cwd, head)
  const history = releaseHistory(cwd, main, lookup)
  const tags = history.reachable
  const latest = tags[0]
  const tagged = latest ? commitAt(cwd, latest) : null
  if (tagged && tagged !== head && isAncestor(cwd, head, tagged)) {
    logger.log('A newer Windows snapshot superseded this run.')
    return { status: 'superseded' }
  }
  if (tagged && !isAncestor(cwd, tagged, head))
    throw new Error('The latest Windows version is on a different history.')
  if (recoveryTag && (recoveryTag !== latest || tagged !== head))
    throw new Error('The recovery tag differs from the verified Windows revision.')
  const existing = latest ? lookup(cwd, latest) : null
  const recovering = latest && tagged === head
  if (recovering && existing && !existing.isDraft) {
    logger.log(`${latest} is already published.`)
    return { status: 'already-published', gitTag: latest }
  }
  const previous = recovering ? tags[1] : latest
  if (previous && !isAncestor(cwd, commitAt(cwd, previous), head))
    throw new Error('The previous Windows version is on a different history.')
  const commits = releaseCommits(cwd, previous, head)
  const context = {
    cwd,
    commits,
    logger,
    options: { repositoryUrl: `https://github.com/${repository}`, tagFormat: 'v${version}' },
    lastRelease: previous
      ? { gitTag: previous, version: previous.slice(1), gitHead: commitAt(cwd, previous) }
      : {},
  }
  const type = recovering ? null : await analyzeCommits(commitRules, context)
  if (!recovering && !type) {
    logger.log('There are no desktop changes to publish.')
    return { status: 'no-changes' }
  }
  const version = recovering ? latest.slice(1) : nextVersion(history.all[0], type)
  const gitTag = `v${version}`
  context.nextRelease = { version, gitTag, gitHead: head }
  context.nextRelease.notes =
    recovering && existing?.body != null ? existing.body : await generateNotes(commitRules, context)
  requireOnMain(cwd, head)
  await build(context)
  if (commitAt(cwd, 'HEAD') !== head)
    throw new Error('The build changed the verified Windows revision.')
  requireOnMain(cwd, head)
  if (!recovering) git(cwd, 'tag', gitTag, head)
  // Pushing a tag does not require the checked commit to remain the main branch tip.
  await pushTag(gitTag)
  requireOnMain(cwd, head)
  await upload(context)
  logger.log(`Published ${gitTag} from verified revision ${head}.`)
  return { status: recovering ? 'recovered' : 'published', ...context.nextRelease }
}

if (import.meta.main) {
  verifyConditions({}, {})
  const result = await publishWindows({
    cwd: process.cwd(),
    revision: process.env.TWIGCHAT_RELEASE_REVISION,
    recoveryTag: process.env.TWIGCHAT_RECOVERY_TAG,
    repository: process.env.GITHUB_REPOSITORY,
  })
  console.log(result.status)
}
