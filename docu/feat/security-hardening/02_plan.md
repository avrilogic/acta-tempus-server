# Security hardening — Plan

Status: implemented · Last updated: 2026-10-03 · Spec: [`01_spec.md`](01_spec.md)

---

## 1. Approach

Central helpers for "public" user columns and upload paths. Every
`select().from(users)` leak and every upload API switches to them. Entry,
screenshot and document handlers get consistent ability and organisation
checks. The seed moves behind an environment guard.

## 2. Affected parts

| Location                                   | Change                                                    |
| ------------------------------------------ | --------------------------------------------------------- |
| `src/lib/server/user-select.ts`            | new: safe user select columns                             |
| `src/lib/server/uploads.ts`                | new: `UPLOADS_ROOT` under `DATA_DIR`/`/data`              |
| `src/routes/+layout.server.ts`             | user select, seed guard, organisation join for entries    |
| `src/routes/admin/users/+page.server.ts`   | users without hash                                        |
| `src/routes/entries.remote.ts`             | create/delete abilities, organisation on projectId update |
| `src/routes/api/entries/**`                | same checks, no error details                             |
| `src/routes/api/screenshots/**`            | path + organisation/ability                               |
| `src/routes/api/documents/**`              | path + ownership + size                                   |
| `src/routes/api/org/logo/+server.ts`       | path, no SVG                                              |
| `Dockerfile` / `docker-compose.yml` / docs | `/data/uploads`                                           |

## 3. Interfaces and data

- Env: `ALLOW_DEMO_SEED=1` allows the seed despite production; `DATA_DIR`
  optional (default: `/data` if it exists, otherwise `cwd`).
- Upload root: `{DATA_DIR}/uploads/{documents,screenshots,logos}`.
- Logo: PNG/JPEG/WEBP only.

## 4. Decisions

### E1 — Persistence via DATA_DIR

**Chosen:** a helper `getUploadsRoot()` preferring `process.env.DATA_DIR` →
`/data` if writable → fallback `cwd/uploads`.
**Alternative:** hard-code `/data/uploads`.
**Reason:** local development without Docker keeps working; production stays durable.

### E2 — Seed guard

**Chosen:** blocked in production unless `ALLOW_DEMO_SEED=1`.
**Alternative:** remove the seed entirely.
**Reason:** development and demos stay simple; production is safe by default.

### E3 — Document ownership

**Chosen:** read organisation-wide; write/delete owner or `entries:edit:any`.
**Alternative:** only the owner may read.
**Reason:** team collaboration on entries stays possible.

## 5. Risks and way back

| Risk                                           | Early sign         | Way back                              |
| ---------------------------------------------- | ------------------ | ------------------------------------- |
| existing uploads under `cwd/uploads` invisible | 404 after deploy   | copy once to `/data/uploads`          |
| seed missing in existing production databases  | empty organisation | create users manually or set the flag |

## 6. Coverage

| Spec | Implementation                                           |
| ---- | -------------------------------------------------------- |
| A1   | §2 user-select + layout/admin                            |
| A2   | §2 uploads.ts + APIs + Docker                            |
| A3   | layout entry query with project join (also data-loading) |
| A4   | screenshots/[id]                                         |
| A5   | documents APIs                                           |
| A6   | entries.remote + api/entries                             |
| A7   | layout seed guard                                        |
| A8   | logo ALLOWED_TYPES                                       |
