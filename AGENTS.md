# Dashflow reference parity

For every change, record a real interaction video of the affected Dashflow workflow before calling the work complete. Include every affected screen and setting. No side-by-side reference comparison video is required. Exception: purely visual prototypes and tuning (colors, shaders) need only a screenshot or short clip, no video.

Reproduce differences in the native apps first. Match Tinycast's layout, controls, motion and keyboard behavior 1:1 unless Lucas explicitly requests a deviation. Keep approved deviations, including the removed launcher background lines. Use the original Switchy or Clippy for functionality Tinycast does not contain.

Save source recordings, input timelines, the video and verification results under `captures/parity/<date>-<change>/`. Show the video in the final response. Disclose anything unverified instead of claiming parity. Backend-only changes also need a video of the affected observable workflow.

Native build and E2E commands: `docs/VERIFICATION.md`. Source locations and pinned revisions: `docs/PORTING.md`. Use isolated Dashflow test storage and shared fixtures. Preserve personal data and restore any temporary reference-app setting changes through its UI before finishing.

Reference app sources (Tinycast, Switchy, before/after captures) live in `references/` (gitignored, local only).

## Code Standards

Follow `tooling/code-standards/code-standards.md` (Ultracite on Oxlint + Oxfmt, synced from the Home Repo; do not edit it here).

- Fix lint + format: `bun run fix`
- Full check: `bun run check`

## Agent skills

### Issue tracker

Jira, project `DASH`, accessed with the `jira` CLI. Not GitHub issues. See `docs/agents/issue-tracker.md`.

### Triage labels

Default five labels (`needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`). See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: root `GLOSSARY.md` + `docs/adr/`. See `docs/agents/domain.md`.
