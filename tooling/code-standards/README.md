# code-standards

Shared Ultracite, Oxlint and Oxfmt setup for Lucas's JavaScript and TypeScript projects.

The source lives in the Home Repo (`itslucadev/home`, `packages/code-standards`).
Each project holds a synced copy in `tooling/code-standards/`, so CI, Vercel and lone clones work without the Home Repo.
Never edit a project copy: change the source, then run `bun run sync` in the Home Repo and commit the result in each project.

- `oxlint.ts`: base config (Ultracite core + anti-slop) and shared `ignorePatterns`
- `react.ts`: add-on for React projects; components as function declarations. List it after Ultracite's `react` preset.
- `vitest.ts`: add-on for Vitest projects; allows up to 10 `expect()` per test. List it after Ultracite's `vitest` preset.
- `oxfmt.ts`: formatter config
- `code-standards.md`: the rules agents follow; each project's AGENTS.md points here

Projects need `ultracite`, `oxlint` and `oxfmt` as devDependencies; Vite+ projects add them too, at the versions `vite-plus` bundles, because the shared files import them.

Setup notes collected during the first rollout:

- Root configs must repeat `ignorePatterns`, `jsPlugins`, `settings` and `options` (e.g. `typeAware`): Oxlint does not inherit them from `extends`.
- If `tsc` type-checks the config files, enable `allowImportingTsExtensions` with `noEmit` for the `.ts` import paths.
- Projects with a Tailwind v4 theme should set `sortTailwindcss.stylesheet` in their Oxfmt config, or class strings get reordered wrongly.
- shadcn: extend `ultracite/oxlint/shadcn` directly (needs `@shadcn/lint`) and add its `jsPlugins` on the root config. `settings.shadcn.ui` is an import prefix (e.g. `@acme/ui/components`), not a folder. In monorepos, point the app's components.json `tailwind.css` at the app stylesheet or set `settings.shadcn.themeImports`; shadcn v4 `cn-*` marker classes may need allowing in `shadcn/no-unknown-classes`. Monorepo UI packages need the `components/ui` relaxation repeated for their own path.
