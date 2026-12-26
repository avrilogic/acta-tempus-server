# Tasks: Agents manage master data; no write window in a personal organisation

**Input**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md),
[data-model.md](data-model.md), [contracts/](contracts/)

Tests are part of the feature (constitution V).

## Phase 1: Setup

- [x] T001 Migration `drizzle/0011_agent_master_data.sql` and schema in `src/lib/server/db/schema.ts`: table `master_data_changes` (data-model.md, indexes, checks), `api_keys.write_window_unlimited`, `agent_via` on `customers`, `projects`, `activities`; snapshot types `CustomerSnapshot`, `ProjectSnapshot`, `ActivitySnapshot`; `agentVia` in `Customer`, `Project`, `Activity` of `src/lib/types.ts`; `ApiKeyScope` gets `masterdata`

## Phase 2: Foundational

- [x] T002 [P] Pure rules `src/lib/masterdata/rules.ts`: limits, `#RRGGBB`, status list, `deriveShortName`, `initialsOf`, `nameKey`, snapshot builders and `sameSnapshot` (without `agentVia`), `changedFields` (data-model.md "Pure rules")
- [x] T003 [P] `windowRange(today, days | null)` in `src/lib/agent/window.ts`; reasons `duplicate`, `referenced` in `src/lib/agent/errors.ts`
- [x] T004 [P] `masterdata` event and `publishOrgEvent(orgId)` in `src/lib/server/events.ts`
- [x] T005 Write path `src/lib/server/master-data.ts`: `createCustomer/updateCustomer/deleteCustomer`, same for projects and activities, in the caller's transaction, `Actor` + `operationId`, rules from T002, customer and lead scoped to the organisation, change rows, `agent_via`, nulled projects logged on a customer delete (R3)
- [x] T006 Route all app writers through T005 and publish `publishOrgEvent`: `src/routes/projects/+page.server.ts`, `src/routes/customers/+page.server.ts`, `src/routes/settings/activities/+page.server.ts`, `src/lib/server/trpc/routers/onboarding.ts`, `src/lib/server/default-activities.ts`, `src/lib/server/deletion.ts` (`deleteProject`); valibot limits in `src/lib/schemas/{customer,project,activity}.ts` from T002

## Phase 3: User Story 1 — unlimited window (P1)

- [x] T007 [US1] `src/lib/server/api-keys.ts`: `writeWindowDays: number | null`, `unlimitedAllowed`, store 90 + flag (R1), list shows null; `src/lib/server/trpc/routers/api-keys.ts` input
- [x] T008 [US1] `src/lib/server/mcp/principal.ts` `windowDays: number | null`; `shape.ts` `writeWindow`; `tools/read.ts` whoami shape (contracts/mcp.md)
- [x] T009 [US1] `src/lib/components/agent/ApiKeyDialog.svelte` and the key list: "Unbegrenzt" (preset for personal), texts in `src/lib/i18n/messages/{de,en}.ts`

## Phase 4: User Story 2 — read master data (P1)

- [x] T010 [US2] `list_projects` extended (filters, paging, new fields) in `src/lib/server/mcp/tools/read.ts`
- [x] T011 [US2] `get_project`, `list_customers`, `list_activities` in `src/lib/server/mcp/tools/masterdata.ts`, registered in `src/lib/server/mcp/server.ts`

## Phase 5: User Story 3 — write master data (P2)

- [x] T012 [US3] Right `masterdata`: `NEEDS` in `principal.ts`, `masterdataAllowed` and the 403 in `api-keys.ts`, the checkbox in `ApiKeyDialog.svelte`
- [x] T013 [US3] `create_/update_customer`, `create_/update_project`, `create_/update_activity` in `tools/masterdata.ts` through `once()` and T005, duplicate check under the organisation lock (R6), `publishOrgEvent`; instructions in `server.ts`

## Phase 6: User Story 4 — history, marker, undo (P2)

- [x] T014 [US4] `src/lib/server/master-data-history.ts`: `rowHistory`, `revertMasterDataOperation` (R4, R5)
- [x] T015 [US4] `revert_change` for master-data operations in `src/lib/server/mcp/tools/revert.ts`, offered with `masterdata`
- [x] T016 [US4] Router `src/lib/server/trpc/routers/master-data.ts` (`history`, `revert`), registered in `router.ts`
- [x] T017 [US4] `src/lib/components/agent/MasterDataHistory.svelte` in the project, customer and activity dialogs; marker on cards and rows (`src/routes/projects/+page.svelte`, `src/routes/projects/[id]/+page.svelte`, `src/routes/customers/+page.svelte`, `src/routes/settings/activities/+page.svelte`)

## Phase 7: Tests and polish

- [x] T018 [P] `e2e/master-data-rules.spec.ts` (T002, T003)
- [x] T019 `e2e/mcp.spec.ts` 015 block (contracts/mcp.md, quickstart 1–5), tool count
- [x] T020 [P] `e2e/api.spec.ts`: `masterData.*`, `apiKeys` with null window and `masterdata`
- [x] T021 `e2e/master-data.spec.ts`: marker, history, undo, live reload of a second page, form limits
- [x] T022 Docs: `CLAUDE.md` (write path, tests), `docu/agent-bridge.md`, `CHANGELOG.md` (Unveröffentlicht), spec status
- [x] T023 `npm run check`, `npm run lint`, migration drift, then Fable reviews the result

## Dependencies

T001 → T002–T004 → T005 → T006; US1 (T007–T009) needs only T001/T003; US2
needs T001; US3 needs T005 and T012; US4 needs T005 and T013. Tests after
their story.
