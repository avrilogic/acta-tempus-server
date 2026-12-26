# Data loading — Spec

Status: implemented · Last updated: 2026-10-03

What must hold, not how it is built.

---

## 1. Problem

The root layout loads the entire entry history on every request (for org
admins even across tenants, without an organisation join) and filters in
memory. The schema has no indexes on hot columns (`org_id`, `user_id`,
`project_id`, `date`). Reports and budget pages scale linearly with the
history.

## 2. Goal

Entry queries are organisation-safe in SQL; hot paths have indexes; the layout
delivers a limited, documented period; pages with a longer horizon load what
they need on the server.

### Non-goals

- Full cursor pagination of the entire history in the UI
- Moving away from SQLite (done later in `feat/multi-node`)
- Client-side infinite scroll

## 3. Requirements

| ID  | Requirement                                                                                                                                                                                                                                              | Why                                      |
| --- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------- |
| A1  | Entries visible to an organisation come only through the join/filter `projects.orgId = user.orgId` (members additionally `userId`).                                                                                                                      | tenant isolation + correctness           |
| A2  | Indexes exist at least on `time_entries(user_id)`, `time_entries(project_id)`, `time_entries(date)`, `projects(org_id)`, `customers(org_id)`, `users(org_id)`, `attendance_records(user_id,date)`, `documents(entry_id)`, `screenshots(org_id,user_id)`. | query cost                               |
| A3  | The root layout loads entries only for the last 90 days (including today).                                                                                                                                                                               | limits the payload                       |
| A4  | `/auswertung` (now `/reports`) loads entries on the server for the selected period (default: current month, max. 366 days).                                                                                                                              | reports stay correct                     |
| A5  | Project and customer budgets use server-side aggregates (`SUM(duration_sec)` per `projectId` in the organisation), not the layout entry list.                                                                                                            | budgets independent of the 90-day window |

## 4. Acceptance

| ID  | Check                                                           | Expected                                |
| --- | --------------------------------------------------------------- | --------------------------------------- |
| A1  | SQL/code review + org admin with two organisations              | only the own organisation's entries     |
| A2  | schema contains `index(...)` on the columns above; `db:push` ok | indexes created                         |
| A3  | layout payload with entries older than 90 days                  | old entries missing from `data.entries` |
| A4  | change the reports period                                       | totals match the range                  |
| A5  | project with entries older than 90 days                         | the budget shows the full hours         |

## 5. Open questions

| Question | Effect | Status        |
| -------- | ------ | ------------- |
| —        | —      | none blocking |
