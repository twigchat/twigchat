import { createRequire } from 'node:module'
import { pathToFileURL } from 'node:url'
import { affectedApps, commitFiles } from './app-changes.mjs'

const requireRelease = createRequire(import.meta.resolve('semantic-release'))
const analyzer = await import(
  pathToFileURL(requireRelease.resolve('@semantic-release/commit-analyzer'))
)
const notes = await import(
  pathToFileURL(requireRelease.resolve('@semantic-release/release-notes-generator'))
)

function desktopContext(context) {
  return {
    ...context,
    commits: context.commits.filter(
      (commit) => affectedApps(commitFiles(commit.hash, context.cwd)).desktop,
    ),
  }
}

export function analyzeCommits(config, context) {
  const desktop = desktopContext(context)
  return analyzer.analyzeCommits(config, {
    ...desktop,
    // semantic-release's CLI applied this preprocessing before its analyzer.
    commits: desktop.commits.filter(
      (commit) => !/\[skip\s+release]|\[release\s+skip]/i.test(commit.message),
    ),
  })
}

export function generateNotes(config, context) {
  return notes.generateNotes(config, desktopContext(context))
}
