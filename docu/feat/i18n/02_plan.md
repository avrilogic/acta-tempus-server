# Internationalisation (i18n) — Plan

Status: implemented · Last updated: 2026-10-03 · Spec: [`01_spec.md`](01_spec.md)

---

## 1. Approach

Light, typed message catalogues (`de`/`en`) plus a reactive locale module in
Svelte 5. Locale resolution on the server (user → cookie → Accept-Language →
organisation default → `de`), persisted in the database and a cookie. No URL
prefix, no code-generation tooling in v1 — catalogues are TS modules, falling
back to German for a missing key.

## 2. Affected parts

| Location                       | Change                                                         |
| ------------------------------ | -------------------------------------------------------------- |
| `src/lib/i18n/*`               | new: locale types, catalogues, `t()`, format helpers, resolver |
| `src/lib/server/db/schema.ts`  | `users.locale`, `organizations.defaultLocale`                  |
| `src/hooks.server.ts`          | resolve the locale → `locals.locale`, `html lang`              |
| `src/routes/+layout.server.ts` | `locale` to the client                                         |
| `src/routes/+layout.svelte`    | navigation/chrome via `t()`, set the locale                    |
| `src/routes/profile/*`         | save the language choice                                       |
| `src/routes/settings/*`        | organisation default language                                  |
| core pages + modal             | strings to keys                                                |
| `src/app.html`                 | `lang="%lang%"`                                                |

## 3. Interfaces and data

```
users.locale                 text null   -- 'de' | 'en'
organizations.default_locale text not null default 'de'

locals.locale / data.locale  AppLocale
cookie: locale               optional, synced on login/change
```

Priority: user.locale → cookie → Accept-Language (if supported) →
org.defaultLocale → `de`.

## 4. Decisions

### E1 — Own catalogue module instead of Paraglide / URL i18n

**Chosen:** TS message maps + `t('nav.today')`.
**Alternative:** Paraglide JS with message files / `svelte-i18n`.
**Reason:** the spec rules out locales in URLs; Paraglide is optimised for
route prefixes. The own solution is lean, runes-friendly, no build plugin.

### E2 — MVP languages de + en only

**Chosen:** two catalogues; a third language later as a new map file.
**Alternative:** fr from the start.
**Reason:** spec MVP; manageable catalogue size.

### E3 — Organisation default without a lock

**Chosen:** the organisation default is only a fallback; a user override is
always possible.
**Alternative:** the organisation enforces a language.
**Reason:** spec A8; the lock question is non-blocking and resolved as "no lock".

### E4 — Gradual coverage

**Chosen:** infrastructure + chrome + auth + dashboard + entry modal + profile +
settings + calendar/time core in v1; the rest migrates with the same pattern.
**Alternative:** all pages at once.
**Reason:** deliverable and testable against acceptance A1–A9; more pages
follow the established pattern.

## 5. Risks and way back

| Risk                       | Early sign                      | Way back                       |
| -------------------------- | ------------------------------- | ------------------------------ |
| missed hard-coded strings  | English UI shows German islands | add the key                    |
| schema push of the columns | drizzle conflict                | `db:push --force` pre-launch   |
| cookie vs. user drift      | wrong language after login      | resolver: the user always wins |

## 6. Coverage

| Spec | Implementation                                                 |
| ---- | -------------------------------------------------------------- |
| A1   | catalogues de/en                                               |
| A2   | users.locale + cookie + resolver                               |
| A3   | profile select + invalidateAll                                 |
| A4   | layout/modal/core pages on `t()`                               |
| A5   | validation keys in schemas/remote functions where user-visible |
| A6   | `formatDate`/`weekdayNames` via Intl                           |
| A7   | hooks transformPageChunk `%lang%`                              |
| A8   | organizations.defaultLocale + settings                         |
| A9   | `t()` falls back to de, then the key                           |
