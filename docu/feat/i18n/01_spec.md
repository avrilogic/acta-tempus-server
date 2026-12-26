# Internationalisation (i18n) — Spec

Status: implemented · Last updated: 2026-10-03

What must hold, not how it is built. Whoever designs tables or names libraries
here has started the plan — that belongs in [`02_plan.md`](02_plan.md).

---

## 1. Problem

The whole UI and all server feedback are hard-wired to German (navigation,
forms, validation messages, toasts, exports). There is no user or organisation
switch for the display language and no locale-dependent formatting (dates,
numbers and weekdays are pinned to `de`, e.g. `localeCompare(..., 'de')` in
project lists).

As a result, non-German-speaking teams cannot use the app in their working
language, and every new screen doubles the hard-coded strings.

Measurable today: sampling `rg` over `src/**/*.svelte` finds German literals
throughout layout, dashboard, settings, modal and attendance clock — no locale
API, no language switch in profile/settings.

## 2. Goal

A signed-in user sees the app in a supported language of their choice; date
and number formats follow that locale; the choice survives across sessions.

### Non-goals

- Translating user content (project names, customers, entry descriptions,
  documents, notes) — it stays in the language it was entered in.
- Automatic machine translation at runtime.
- Multilingual marketing/landing pages outside the app.
- Legally binding localisation of export formats for authorities (e.g.
  country-specific payroll records) — exports keep their structure; only
  visible column headers/labels follow the UI language where sensible.
- RTL languages in the first stage.
- Localised URL paths (`/time` stays `/time`).

## 3. Requirements

| ID  | Requirement                                                                                                                                                                                              | Why                                         |
| --- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------- |
| A1  | Supported languages are at least **German** and **English**. More languages can be added later without breaking the selection UX.                                                                        | an immediately usable core for mixed teams  |
| A2  | Every signed-in user has a stored display language. Without one, a default applies: cookie/`Accept-Language` first (if supported), otherwise German.                                                     | persistence + a sensible first guess        |
| A3  | The display language can be changed in the profile (account settings); the change applies to the whole app UI without logging in again.                                                                  | the user is in control                      |
| A4  | All **app chrome** texts (navigation, buttons, labels, empty states, dialog titles, help hints) come from the active locale's catalogue — no new hard-coded UI strings in components after this feature. | consistency, maintainability                |
| A5  | Validation and error messages the user sees (forms, toasts, typical 4xx hints) are localised. Internal log messages may stay English/technical.                                                          | UX on errors                                |
| A6  | Date, time, weekday names and number formatting in the UI follow the active locale (not fixed `de`).                                                                                                     | "3.10.2026" vs. "10/3/2026", weekday labels |
| A7  | The active locale sets the page's HTML `lang` attribute.                                                                                                                                                 | a11y / browser                              |
| A8  | Org admins can optionally set an **organisation default language**; it only applies to users without their own choice — the personal choice wins.                                                        | onboarding of new members                   |
| A9  | A missing translation key falls back visibly and safely (fallback locale, ideally German or English) without crashing the page.                                                                          | robustness when extending                   |

## 4. Acceptance

| ID  | Check                                                                    | Expected                                                                 |
| --- | ------------------------------------------------------------------------ | ------------------------------------------------------------------------ |
| A1  | start / switch the app with locale `en` and `de`                         | navigation and core pages (today, time, settings) in the chosen language |
| A2  | set English in the profile, end the session, log in again                | the UI stays English                                                     |
| A3  | switch the language without logging out, navigate through several routes | texts follow the new locale immediately                                  |
| A4  | sample: layout navigation + save-entry dialog + one settings page        | no hard-coded German labels with locale `en`                             |
| A5  | leave a required field empty / a forbidden action                        | message in the active locale                                             |
| A6  | locale `en` vs. `de` on the calendar / weekly grid                       | weekdays and dates differ correctly                                      |
| A7  | page source / DOM `html[lang]`                                           | `lang="en"` or `lang="de"` matching the choice                           |
| A8  | organisation default `en`, new user without a choice                     | UI English at first; after a personal choice `de` it stays `de`          |
| A9  | simulate a missing key (dev)                                             | fallback text or the key, no white screen                                |

## 5. Open questions

| Question                                                                                                                                  | Effect                                                          | Status                                 |
| ----------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------- | -------------------------------------- |
| Is **de + en** enough to start, or should a third language (e.g. fr) ship from the beginning?                                             | will be settled while building (catalogue size)                 | open                                   |
| Should the language apply **per user only**, or also as an enforced organisation lock ("all members see only the organisation language")? | A8 specifies a default with override — a lock would be an extra | open, not blocking (default = no lock) |
| Should email notifications (if added later) use the same user locale?                                                                     | outside the current scope                                       | open, not blocking                     |
| Who maintains translations (developers only vs. an external catalogue/process)?                                                           | plan/tooling                                                    | open, not blocking                     |

No question is `blocking` — the plan may start once de + en is confirmed as the
MVP or silently built that way.
