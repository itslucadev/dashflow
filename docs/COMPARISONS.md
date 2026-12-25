# Comparison pages

`/vs` and `/vs/<app>` in `apps/landing`. One JSON file per app in `src/content/compare`, pictures in `src/assets/vs/<app>`. The rows of the tables are in `src/data/compare-rows.ts`, Dashflow's own cells and the date `checked` in `src/data/compare.ts`. The build stops at a missing or misspelled cell.

## Change or add a claim

1. Open the maker's own page (website, help, release notes, App Store) and read it there. Not from memory, not from another comparison.
2. List that page under `sources` in the JSON file.
3. If no page of the maker covers it, say so or name whose page it is. AltTab's comparisons come from a competitor.
4. A "no" needs a source just like a "yes". Without one, write `Not documented` in the table and leave the claim out of the text.
5. Claims about Dashflow must be true in the code of the first release, limits and Pro included.
6. Each page says plainly where the other app is better.

Check prices, versions and system requirements of all apps again before each release, then change `checked`. Never change the date alone.

## Pictures

- Only real ones: the maker's own (with `source`, shown as a link below) or a recording of our own. No redrawn products. Don't change colours, don't retouch.
- `fit: "contain"` for cut-out panels and wide pictures, `cover` for pictures that fill 16:10.
- Our own pictures of macOS: demo windows only, no names, Dock or Space names.
- Apple: no Spotlight or macOS icon and no pictures from Apple's website. The shortcut stands in for the icon.

**Open before release:** no maker's terms clearly allow a competitor to show icon and screenshots. Ask for written permission or have a lawyer confirm the use.

| App                                    | Contact                                         |
| -------------------------------------- | ----------------------------------------------- |
| Raycast                                | press@raycast.com (asks for written permission) |
| TabTab                                 | hello@tabtabapp.net                             |
| HyperSwitch                            | hyperswitch@bahoom.de                           |
| Paste                                  | hello@pasteapp.io                               |
| Alfred, AltTab, Contexts, Witch, Maccy | through their website or repository             |

To take a maker's pictures off a page, remove `shot`, every `duels[].shot` and `icon` from its JSON file. The page works without them: the first letter stands in for the icon.

Several pictures also show other people's work: link previews, wallpapers, artworks and logos (Paste, Contexts, HyperSwitch, Witch, TabTab, Raycast). A maker's permission may not cover that. Paste's picture also shows four boards with the same names as Dashflow's starter boards: rename ours or remove the picture before release.

The free-shaped icons (Alfred, Contexts, HyperSwitch, Witch) got transparent margin, so all look the same size. Nothing else was changed.

## Domain

The pages say that Dashflow is open source: the repository has to be public before they go live.

`site.url` in `src/site.ts` turns on canonical links, sharing pictures, breadcrumbs and the sitemap. While it is `null` every page is `noindex`.
