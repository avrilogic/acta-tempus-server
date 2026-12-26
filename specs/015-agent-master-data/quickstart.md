# Quickstart: validating 015

Prerequisites: `make deps`, `npm run dev` (dev DB with demo seed), MCP switched
on by the superadmin (Admin → Einstellungen), a key from `/profile/api-keys`.

## Automated

```sh
E2E_BASE_URL=http://localhost:1 npx playwright test e2e/master-data-rules.spec.ts e2e/agent-rules.spec.ts
npm run test:e2e -- e2e/mcp.spec.ts e2e/api.spec.ts e2e/master-data.spec.ts
```

## By hand

1. **Unlimited window**: in the personal organisation (solo account) create a
   key with "Unbegrenzt". `whoami` → `writeWindow.unlimited: true`. Change an
   entry from 200 days ago with `update_entry` → ok. An entry marked
   "Übertragen" → `transferred`.
2. **Read**: `list_customers`, `list_activities`, `list_projects` with
   `customerId` → values match `/customers`, `/settings/activities`,
   `/projects`.
3. **Write**: key with "Stammdaten": `create_customer` "Testkunde",
   `create_project` for it with 120 h, `create_activity` "Workshop". The pages
   show them with the agent marker. `create_customer` "testkunde " again →
   `duplicate`.
4. **History and undo**: open the project's dialog → history lists the
   creation by the agent; change the budget with `update_project` → history
   shows before → after; "Rückgängig" restores it. Book an entry on the new
   project, then `revert_change` of the creation → `referenced`.
5. **Team organisation**: as a member (kai) the key dialog has no
   "Stammdaten"; as the org admin (nora) it does; switching "Agent-Zugriff"
   off stops the key.
6. **Live**: two browser tabs on `/projects` (two people of one organisation);
   an agent change shows in both without reload.
