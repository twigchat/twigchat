# Local Markdown issue tracker

Give each effort its own directory at `.scratch/<effort>/`. Publish a spec as `spec.md` and each ticket as `issues/NN-short-title.md`. Start numbering at `01`. Read a ticket by path or by number within its effort.

`.scratch/` is ignored local working material. In this tracker, publishing means writing the local file. A fresh clone starts without these notes. Preserve the current product contract in `PROJECT.md`, contributor guidance in `docs/`, and lasting architecture decisions in `docs/adr/` so public documentation stands on its own. Record live checks as observations or counts, using fictional identities in fixtures and screenshots. Keep credentials, raw chat captures and personal account details out of tracked files.

Give each open implementation ticket a `Status:` line with a [triage label](triage-labels.md). Set `Status: completed` when its acceptance criteria pass. Append discussion under a `## Comments` heading.

## Wayfinder decisions

Keep the destination, open questions that still need defining, scope exclusions, and an index of resolved decisions in `map.md`. Its label is `wayfinder:map`. Each decision ticket in the effort's `issues/` directory carries the question and these fields.

| Field | Meaning |
| --- | --- |
| Type | One of `research`, `prototype`, `grilling`, or `task` (the corresponding label is `wayfinder:<type>`). |
| Status | Start at `open`. Set `claimed` before starting work and `resolved` when the answer is recorded. |
| Blocked by | List prerequisite ticket numbers in the same effort, or leave empty. |

The next decision is the lowest-numbered open ticket whose prerequisites are all resolved. To finish it, append an `## Answer` with the decision and its evidence, set the status to `resolved`, and add a short link by title under **Decisions so far** in the map.
