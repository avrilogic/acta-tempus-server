-- At least one row in every table, for the test of the move (specs/022). A new
-- table needs a line here; the test names those without.
insert into organizations (id, name, slug, weekly_hours_target, logo_path, created_at, uploads_enabled, default_leave_days, agent_access) values
  ('org-1', 'Müller & Söhne', 'mueller', 38.5, 'logo.png', 1766700000000, true, 27.5, true),
  ('org-2', '', 'leer', 0.1, null, 1766700000001, null, null, false);
insert into users (id, email, username, first_name, last_name, password_hash, org_id, initials, color, weekly_hours_target, onboarding_completed_at, locale, created_at, updated_at, is_superadmin, notification_prefs, disabled_at) values
  ('u-1', 'ärger@example.com', 'eins', 'Zoë', 'O''Neil', '$argon2id$v=19$m=1$x\y', 'org-1', 'ZO', '#2B6CB0', 7.7, 1766700000002, 'de', 1766700000003, 1766700000004, true, '{"disabled": ["timer"], "timerHours": 10.5}', null),
  ('u-2', 'zwei@example.com', 'zwei', '李', '😀', '-', null, 'L', '#000000', null, null, null, 1766700000005, 9007199254740993, false, '{}', 1766700000006);
insert into memberships (user_id, org_id, role, created_at) values ('u-1', 'org-1', 'orgadmin', 1), ('u-2', 'org-1', 'member', 2);
insert into customers (id, org_id, name, short_name, city, color, initials, agent_via) values
  ('c-1', 'org-1', 'NULL', '\N', '{"a",b}', '#111111', 'N', 'Claude');
insert into projects (id, org_id, title, customer_id, status, budget_hours, billable, lead, description) values
  ('p-1', 'org-1', 'Zeile eins
Zeile zwei	Tab', 'c-1', 'active', 120.25, false, 'u-2', 'C:\Pfad\neu "x"'),
  ('p-2', 'org-1', 'ohne Kunde', null, 'done', 0, true, null, '');
insert into activities (id, org_id, name, icon) values ('a-1', 'org-1', 'Entwicklung', 'code');
insert into api_keys (id, user_id, org_id, name, lookup, secret_hash, scopes, expires_at, created_at, last_used_at) values
  ('k-1', 'u-1', 'org-1', 'Laptop', 'abcd', 'ff00', '["read","book"]', 1798236000000, 1766700000000, null);
insert into time_entries (id, user_id, project_id, activity_id, date, started_at, duration_sec, description, billable, transferred, version, agent_via) values
  ('e-1', 'u-1', 'p-1', 'a-1', 1766703600123, 1766703600123, 5400, 'Größe — ok', true, false, 3, 'Claude'),
  ('e-2', 'u-2', 'p-2', null, 1766617200000, 1766617200000, 1, '', false, true, 0, null),
  -- Before 1970, and in the hour that comes twice.
  ('e-3', 'u-2', 'p-2', null, -86400001, -86400001, 60, 'alt', false, true, 0, null),
  ('e-4', 'u-2', 'p-2', null, 1761438600000, 1761438600000, 60, '2025-10-26 02:30', false, true, 0, null);
insert into documents (id, entry_id, org_id, user_id, filename, mime_type, size, created_at, project_id, key_id) values
  ('d-1', 'e-1', 'org-1', 'u-1', 'Bild ä.png', 'image/png', 2147483647, 1, null, 'k-1'),
  ('d-2', null, 'org-1', 'u-1', 'plan.pdf', 'application/pdf', 1, 2, 'p-1', null);
insert into screenshots (id, user_id, org_id, project_id, captured_at, width, height, size) values
  ('s-1', 'u-1', 'org-1', 'p-1', 1, 1920, 1080, 4711);
insert into attendance_records (id, user_id, org_id, date, clocked_in, clocked_out, unresolved, created_at, updated_at) values
  ('att-1', 'u-1', 'org-1', 1766617200000, 1766646000000, null, true, 1, 2);
insert into holiday_regions (id, country_code, country_name, subdivision_code, subdivision_name, created_at) values
  ('r-1', 'DE', 'Deutschland', 'DE-BE', 'Berlin', 1);
insert into imported_holidays (id, region_id, date, name) values ('h-1', 'r-1', '2026-12-25', '1. Weihnachtstag');
insert into org_holiday_regions (org_id, region_id) values ('org-1', 'r-1');
insert into holiday_sync_config (id, updated_at, is_active) values ('main', 1, true);
insert into sessions (id, user_id, expires_at, created_at, scope_org_id) values
  ('hash', 'u-1', 1798236000000, 1, null), ('hash-2', 'u-1', 1798236000000, 1, 'org-1');
insert into former_memberships (user_id, org_id, ended_at) values ('u-2', 'org-1', 1798236000000);
insert into session_proofs (session_id, org_id, until) values ('hash', 'org-1', 1798236000000);
insert into org_providers (org_id, label, issuer, client_id, client_secret, tested_at, enabled, required, updated_by, updated_at) values
  ('org-1', 'Entra', 'https://login.test', 'acta', 'c2VhbGVk', 1, true, false, 'u-1', 1);
insert into identities (id, org_id, issuer, subject, user_id, created_at) values
  ('idn-1', null, 'https://id.test', 'sub', 'u-1', 1), ('idn-2', 'org-1', 'https://id.test', 'sub', 'u-2', 1);
insert into work_absences (id, org_id, user_id, date, type, created_at) values ('w-1', 'org-1', null, 1766617200000, 'sick', 1);
insert into work_time_contracts (id, user_id, org_id, valid_from, weekly_hours_target, created_at, leave_days_per_year, work_days) values
  ('ct-1', 'u-1', 'org-1', 1735686000000, 38.333333333333336, 1, 0.30000000000000004, '[1,2,3]');
insert into active_timers (user_id, org_id, project_id, activity_id, state, started_at, segment_started_at, accumulated_ms, updated_at, billable, segments, undo) values
  ('u-1', 'org-1', 'p-1', 'a-1', 'paused', 1766703600000, null, 86400000, 1, null, '[{"from": 1766703600000, "to": 1766703660000}]', null),
  ('u-2', 'org-1', 'p-2', null, 'running', 1766703600000, 1766703600000, 0, 1, true, '[]', '{"text": "a\"b\\c\nd é 😀", "n": 0.1, "null": null}');
insert into notifications (id, user_id, org_id, type, data, created_at) values
  ('n-1', 'u-1', 'org-1', 'invite', '{"name": "Müller"}', 1);
insert into org_invites (id, org_id, token, role, created_by, created_at) values ('i-1', 'org-1', 'tok', 'member', 'u-1', 1);
insert into mail_codes (purpose, email, code_hash, tries, expires_at) values ('password', 'a@one.test', 'abc', 2, 1766617200000);
insert into mails (id, user_id, letter, next_at, expires_at) values ('mail-1', 'u-1', '{"subject": "Grüße", "text": "a", "html": "<b>"}', 1, 2);
insert into tickets (id, purpose, content, expires_at) values ('hash', 'seats', '{"org": "org-1"}', 1766617200000);
insert into platform_settings (key, value, updated_at) values ('text', '"a"', 1), ('flag', 'true', 2), ('null', 'null', 3), ('list', '[1, 2.5, "x"]', 4);
insert into leave_adjustments (id, user_id, org_id, year, kind, days, effective_on, created_by, created_at) values
  ('la-1', 'u-1', 'org-1', 2026, 'extra', -0.5, 1766617200000, 'u-2', 1),
  ('la-2', 'u-1', 'org-1', 2026, 'extra', 1, null, null, 1);
insert into leave_years (user_id, org_id, year, override_days, updated_at) values ('u-1', 'org-1', 2026, 12.5, 1);
insert into leaves (id, org_id, user_id, date_from, date_to, half_end, status, created_at, updated_at) values
  ('l-1', 'org-1', 'u-1', 1766617200000, 1767222000000, true, 'approved', 1, 2);
insert into special_days (id, org_id, kind, date_from, date_to, yearly, created_at) values
  ('sd-1', 'org-1', 'closure', 1766530800000, 1766530800000, true, 1);
insert into work_models (id, org_id, name, weekly_hours, created_at, updated_at) values ('m-1', 'org-1', 'Teilzeit', 19.25, 1, 1);
insert into recording_modes (id, org_id, model_id, valid_from, mode, created_at) values
  ('rm-1', 'org-1', null, 1735686000000, 'entries', 1), ('rm-2', 'org-1', 'm-1', 1735686000000, 'clock', 1);
insert into work_assignments (id, org_id, user_id, valid_from, model_id, created_at) values
  ('wa-1', 'org-1', 'u-1', 1735686000000, 'm-1', 1);
insert into entry_changes (op_id, entry_id, user_id, org_id, kind, at, actor_id, via, key_id, before, after) values
  ('op-1', 'e-1', 'u-1', 'org-1', 'created', 1, 'u-1', 'web', null, null, '{"date": 1766703600123, "billable": true}'),
  ('op-2', 'e-1', 'u-1', 'org-1', 'updated', 2, null, 'Claude', 'k-1', '{"a": 1}', '{"a": 2}'),
  ('op-3', 'e-9', 'u-1', 'org-1', 'deleted', 3, null, 'web', null, '{}', null);
-- Its number stays taken.
delete from entry_changes where op_id = 'op-3';
insert into master_data_changes (op_id, org_id, entity, row_id, kind, at, via, after) values
  ('op-4', 'org-1', 'customer', 'c-1', 'created', 1, 'web', '{"name": "NULL"}');
insert into mcp_requests (key_id, request_id, tool, result, created_at) values
  ('k-1', 'req-1', 'whoami', '{"ok": true}', 1), ('k-1', 'req-2', 'book', null, 2);
insert into agent_timer_ops (op_id, user_id, org_id, key_id, kind, previous, after_version, at) values
  ('op-5', 'u-1', 'org-1', 'k-1', 'start', null, 1, 1);
insert into agent_reports (id, kind, title, title_key, text, person_name, client, app_version, created_at, last_at, screenshot_size) values
  ('rep-1', 'bug', 'T', 't', 'x', 'Zoë', 'cli', '0.4.0', 1, 2, 5), ('rep-2', 'idea', 'U', 'u', 'y', 'Zoë', 'cli', '0.4.0', 3, 4, null);
insert into agent_report_sends (id, report_id, key_id, request_id, at, repeat, answer) values
  ('snd-1', 'rep-1', 'k-1', 'req-1', 1, false, '{"number": 1}');
insert into agent_report_jobs (report_id, action, next_at, created_at) values ('rep-1', 'create', 1, 1);
insert into agent_report_updates (report_id, seq, kind, text, at) values ('rep-1', 1, 'reply', 'Danke', 1);
insert into rate_counters (key, count, expires_at) values ('login:x', 3, 1766700000000);
insert into computers (key_id, seen_at) values ('k-1', 1766700000000);
insert into computer_questions (id, key_id, day, asked_by, taken_at, answer, expires_at) values
  ('ask-1', 'k-1', '2026-12-27', 'Claude', null, '{"Ok":[]}', 1766700000000);
