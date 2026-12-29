# Documentation — ActaTempus

For developers, operators and AI agents.

| File                                   | What it covers                                                |
| -------------------------------------- | ------------------------------------------------------------- |
| [architecture.md](architecture.md)     | how the program is built: crates, a call, live events         |
| [development.md](development.md)       | setup, commands, tests, conventions, how to add things        |
| [database.md](database.md)             | every table, migrations, conventions                          |
| [auth-roles.md](auth-roles.md)         | sessions, organisations, roles and abilities, checking access |
| [routes.md](routes.md)                 | pages and HTTP addresses, who may open them, what they load   |
| [agent-bridge.md](agent-bridge.md)     | the MCP service for agents, API keys, reports                 |
| [docker.md](docker.md)                 | the image, the registry, all settings                         |
| [seats.md](seats.md)                   | a page of one's own that sets the seats of an organisation    |
| [providers.md](providers.md)           | signing in with an OpenID Connect provider                    |
| [deploy/docker.md](deploy/docker.md)   | guide: one host with Compose, Caddy and HTTPS                 |
| [deploy/k3s.md](deploy/k3s.md)         | guide: Helm chart on k3s                                      |
| [deploy/windows.md](deploy/windows.md) | guide: Windows without Docker, double click or service        |
| [release.md](release.md)               | versions, changelog, releases (German)                        |

Feature specs: [specs/](../specs/README.md) (from 008) and [feat/](feat/README.md)
(older). They describe why a feature is the way it is; file names in them can be of
an earlier time.

## Orientation for AI agents

- **Shape:** one Rust program (`backend/`) serves a Connect API in binary protobuf
  (`proto/`), `/mcp`, files, and a static SvelteKit 3 app (`webui/`) built into it.
  PostgreSQL is the only other part; without one the data is in an SQLite file.
- **Language:** UI in German (English available), URL paths, code and documentation
  in English.
- **Backend:** plain SQL through `platform::db`, one crate per area, pure rules in
  `backend/crates/rules`. A crate may use only what
  [architecture.md](architecture.md#the-crates) says; a test holds it.
- **Web app:** Svelte 5 runes; pages call functions of `webui/src/lib/calls/`, never
  the generated clients; after a change `await refreshAll()` from
  `webui/src/lib/refresh.svelte.ts`.
- **Access:** every call has a line in its area's `ACCESS`; the web app only hides
  what is not allowed.
- **Time:** seconds for durations, epoch milliseconds for instants, local midnight in
  `TZ` for days.

| Task                       | Where                                                                                 |
| -------------------------- | ------------------------------------------------------------------------------------- |
| Add or change a call       | `proto/`, then [development.md](development.md#add-a-call)                            |
| New page                   | `webui/src/routes/(app)/<name>/`, see [development.md](development.md#add-a-page)     |
| Change the schema          | `migrations/` and `migrations-sqlite/`, [database.md](database.md#migrations)         |
| Who may do what            | `backend/crates/rules/src/permissions.rs`, `webui/src/lib/permissions.ts`             |
| Write time entries         | `backend/crates/entries/src/entry_store.rs`, nowhere else                             |
| Write customers, projects  | `backend/crates/entries/src/master_data.rs`, nowhere else                             |
| Working time, leave        | `backend/crates/rules/src/worktime/`, `backend/crates/rules/src/leave/`               |
| Settings of the program    | `backend/crates/platform/src/config.rs`, [docker.md](docker.md#configuration)         |
| What every page has loaded | `webui/src/lib/frame.ts`, `webui/src/routes/(app)/+layout.ts`                         |
| Entry dialog, timer        | `webui/src/lib/components/SaveEntryModal.svelte`, `webui/src/lib/stopwatch.svelte.ts` |
| Tell somebody something    | `notify()` in `backend/crates/platform/src/notifications.rs`, [mail.md](mail.md)      |
| Texts                      | `webui/src/lib/i18n/messages/`                                                        |
