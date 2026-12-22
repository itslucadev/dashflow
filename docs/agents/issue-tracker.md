# Issue tracker: Jira

Issues and specs for this repo live in Jira: project **Dashflow**, key `DASH`, https://itslucadev.atlassian.net/browse/DASH.

Use the `jira` CLI (jira-cli). Always pass `-p DASH`: the CLI's default project is another one. Its token sits in the macOS login keychain, which is locked in a plain SSH session, so run it in a local terminal or a T3 thread on that Mac. If `jira me` fails, stop and tell the user; do not file the issue somewhere else.

## Conventions

- **Create an issue**: `jira issue create -p DASH -t Task -s "<title>" -l <label> --no-input --raw -T <body.md>`. The body is Markdown, `-l` repeats, `--raw` prints JSON with the new `key`.
- **Hierarchy**: Epic > Task or Bug > Sub-task. An issue that will get child issues (a spec, a map) is an Epic. Add `-P <parent>` on create: a Task or Bug under an Epic, a Sub-task under a Task or Bug.
- **Read an issue**: `jira issue view <key> --plain --comments 50`. Use `--raw` for JSON.
- **List issues**: `jira issue list -p DASH -q "statusCategory != Done" --plain --columns key,type,status,labels,summary`. `-q` takes JQL, for example `labels = ready-for-agent` or `parent = DASH-1`. An empty result exits with an error message.
- **Comment**: `jira issue comment add <key> --no-input -T <comment.md>`.
- **Labels**: `jira issue edit <key> --no-input -l <add> -l -<remove>`. Labels you do not name stay.
- **Edit the body**: `jira issue edit <key> --no-input -b "$(cat <body.md>)"`. It replaces the whole body, so read it first.
- **Assign**: `jira issue assign <key> "$(jira me)"`; `x` instead of the name unassigns.
- **State**: `jira issue move <key> "In Progress"`. States: Backlog, Selected for Development, In Progress, Done.
- **Close**: comment with the reason, then move to Done. For a rejected issue also add the `wontfix` label.
- **Blocking**: `jira issue link <blocker> <blocked> Blocks`. A ticket is unblocked when every blocker is Done. Its blockers and their states:
  `jira issue view <key> --raw | jq -r '.fields.issuelinks[] | select(.type.inward == "is blocked by" and .inwardIssue) | "\(.inwardIssue.key) \(.inwardIssue.fields.status.name)"'`

## Pull requests as a triage surface

**PRs as a request surface: no.** _(Set to `yes` if this repo treats external PRs as feature requests; `/triage` reads this flag.)_

## When a skill says "publish to the issue tracker"

Create a Jira issue in project `DASH`.

## When a skill says "fetch the relevant ticket"

Read it as in **Read an issue**, including the comments.

## Wayfinding operations

Used by `/wayfinder`. The **map** is an Epic with **child** Tasks as tickets.

- **Map**: an Epic labelled `wayfinder:map`, holding the Notes / Decisions-so-far / Fog body.
- **Child ticket**: a Task with `-P <map>`, labelled `wayfinder:<type>` (`research`/`prototype`/`grilling`/`task`).
- **Frontier**: list the map's open, unassigned children, then drop any with an open blocker (see **Blocking**); first by key wins.
  `jira issue list -p DASH -q "parent = <map> AND statusCategory != Done AND assignee IS EMPTY" --plain --columns key,status,summary`
- **Claim**: assign the ticket to yourself, the session's first write.
- **Resolve**: comment with the answer, move to Done, then append a context pointer (gist + link) to the map's Decisions-so-far.
