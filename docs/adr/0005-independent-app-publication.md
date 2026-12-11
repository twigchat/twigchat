# Independent app publication from verified revisions

Status: accepted

## Context

Twigchat publishes a Windows desktop app, a standalone static website and a stateless Kick sign-in Worker. A push changing one app must not build or publish another. GitHub's native path filters can run unrelated workflows after a large push or a diff timeout, and can miss affected files beyond their result limit.

The semantic-release CLI verifies that it can push the checked HEAD to the release branch before publishing. A website-only push during Windows checks makes that preflight fail. Once app workflows are independent, the website push schedules no replacement desktop release, leaving the verified desktop change unpublished. The former recovery hook also required a tag exactly at the current HEAD, so an unrelated later commit hid a failed tagged release.

## Decision

Use one unfiltered `main` push dispatcher and a full local Git diff to select each app's reusable workflow. Keep separate app concurrency groups and manual entry points. Scope the groups by branch and retain pending runs with `queue: max`, so a skipped feature-branch dispatch or a manual recovery cannot displace production work. Pull requests use the same app input policy. Once an app workflow acquires its group, select current `main`, because detectors can finish out of order. Windows pins the selected SHA before checks; Pages and the Worker test and deploy the selected checkout under their own locks. Pages builds and deploys in the same rerunnable job and names artifacts per attempt.

Publish Windows updates from the immutable commit that passed the Windows checks. Keep semantic-release's existing Conventional Commit analyzer, release-skip markers and release-notes generator, while a small Windows publisher owns stable version allocation, signed building, tag pushing and asset publication. Push only the version tag, never the moving integration or release branch. The app's concurrency group serializes this sequence. Refuse mismatched or modified checkouts and divergent release histories. Refresh `main` and verify the checked SHA remains reachable before and after building and before uploading, allowing unrelated fast-forwards while rejecting removed source. Skip older queued snapshots once a newer Windows tag supersedes them.

Before a manual retry, inspect the latest reachable stable tag's GitHub release. If publication is incomplete, check and build that tagged revision, retaining the existing version and draft notes. Missing notes are regenerated from the tagged commit range. Newer desktop releases may supersede incomplete earlier versions. An unpublished tag whose source was discarded remains a reserved version but is excluded from recovery and commit baselines. New versions are allocated above all tags. A published divergent history fails visibly. Verify source reachability immediately before promoting a draft, and protect main against force pushes because GitHub's Git and release operations are not one transaction.

## Consequences

Unrelated commits cannot invalidate an already verified desktop snapshot, and website changes cannot allocate Windows build runners or invoke the Worker publisher. Recovery explicitly checks the source it will publish.

The publisher supports the project's stable Windows versions and one release branch. It does not reproduce semantic-release's npm, maintenance-branch, prerelease or multi-channel machinery. Isolated Git tests cover version selection, publication ordering, interleaved unrelated pushes, failures after tagging and source-pinned recovery. Hosted Windows checks still determine release readiness.
