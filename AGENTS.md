# Dashflow reference parity

For every change, record a real interaction video comparing Tinycast with Dashflow before calling the work complete. Show both apps side by side, clearly labelled "Tinycast" and "Dashflow", performing the same inputs and transitions. Include every affected screen and setting. A Dashflow-before/Dashflow-after comparison does not satisfy this requirement.

Reproduce differences in the native apps first. Match Tinycast's layout, controls, motion and keyboard behavior 1:1 unless Lucas explicitly requests a deviation. Keep approved deviations, including the removed launcher background lines. Use the original Switchy or Clippy for functionality Tinycast does not contain; label that reference explicitly. Exception: the keystroke visualizer (Keystrokes) needs no reference comparison video; record a labelled Dashflow video of the affected workflow instead.

Save source recordings, input timelines, comparison video and verification results under `captures/parity/<date>-<change>/`. Show the comparison video in the final response. Disclose any missing or unverified comparison instead of claiming parity. Backend-only changes also need a video of the affected observable workflow.

Native build and E2E commands: `docs/VERIFICATION.md`. Source locations and pinned revisions: `docs/PORTING.md`. Use isolated Dashflow test storage and shared fixtures. Preserve personal data and restore any temporary reference-app setting changes through its UI before finishing.

Reference app sources (Tinycast, Switchy, before/after captures) live in `references/` (gitignored, local only).
