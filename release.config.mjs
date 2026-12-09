export const commitRules = {
  preset: 'conventionalcommits',
  releaseRules: [
    { breaking: true, release: 'major' },
    { type: 'feat', release: 'minor' },
    { release: 'patch' },
  ],
}

export default {
  branches: ['main'],
  tagFormat: 'v${version}',
  plugins: [
    ['@semantic-release/commit-analyzer', commitRules],
    ['@semantic-release/release-notes-generator', { preset: 'conventionalcommits' }],
    './scripts/windows-release.mjs',
  ],
}
