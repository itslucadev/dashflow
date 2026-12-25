# Third-party references

Dashflow's porting references are Tinycast by Ammar Abueammar and contributors (AGPL-3.0-or-later), Switchy and contributors (GPL-3.0; a fork of AltTab, https://github.com/lwouis/alt-tab-macos, by lwouis and contributors, GPL-3.0), Handy and contributors (MIT), Vorssaint and contributors (GPL-3.0-or-later), and Lucas's Clippy.

The UI runtime is Exact by Expo and contributors (MIT). Exact includes its own third-party dependencies and notices. Preserve their notices when distributing binaries.

Updates of the Official Build use Sparkle (https://github.com/sparkle-project/Sparkle, 2.11.1) by Andy Matuschak and contributors (MIT, with the further licenses named in its LICENSE file). The app bundle contains Sparkle.framework; include that LICENSE when distributing binaries.

Reference URLs and pinned revisions are in `docs/PORTING.md`. This notice does not claim that every referenced feature has been ported. Model files and assets require their own license review before distribution.

`apps/native/data/assets/characters.txt` contains the 2,136 base Emoji/Unicode records extracted from Tinycast's `EmojiData.generated.swift` at the pinned revision in `docs/PORTING.md`. The data and associated port remain under AGPL-3.0-or-later. Reproduce the extraction with `python3 apps/native/tools/port-tinycast-data.py` from the repository root.

The emoji grid, navigation geometry, search scoring, settings previews and ordered stores are Rust/Contract ports of the Tinycast source files named in `docs/PORTING.md`. The eight `data/assets/EmojiKeywords` packs are copied unchanged by `tools/port-tinycast-data.py`; Tinycast's upstream notices are preserved in `licenses/Tinycast-NOTICE.md`.

Trackpad Controls (`apps/native/data/src/trackpad/`) is a Rust port of parts of SlideSense by its contributors (MIT, `licenses/SlideSense-LICENSE.txt`): reading touches, the edge slide and the overlay's size and timing. Brightness of external displays follows m1ddc (MIT, `licenses/m1ddc-LICENSE.txt`). Revisions are in `docs/PORTING.md`.
