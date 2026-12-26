-- The tables as migrations/0000 to 0015 leave them, in SQLite's words. From here
-- on every change comes twice: here and in migrations/ (a test in src/db/mod.rs compares
-- the tables).
--
-- Instants are epoch milliseconds in both; a day (`timestamptz` there) is one, too.
-- JSON is text. `names` and `nocase_unicode` are the program's own collations
-- (src/db/sqlite.rs): names in the order of a dictionary, and without upper and
-- lower case.

create table activities (
  id text primary key not null,
  org_id text not null,
  name text collate names not null,
  color text default '#2B6CB0' not null,
  icon text,
  agent_via text,
  constraint activities_org_id_organizations_id_fk foreign key (org_id) references organizations(id) on delete cascade
);
create index activities_org_id_idx on activities (org_id);

create table attendance_records (
  id text primary key not null,
  user_id text not null,
  org_id text not null,
  date integer not null,
  type text default 'work' not null,
  clocked_in integer not null,
  clocked_out integer,
  note text default '' not null,
  unresolved boolean default false not null,
  created_at integer not null,
  updated_at integer not null,
  constraint attendance_records_user_id_users_id_fk foreign key (user_id) references users(id) on delete cascade,
  constraint attendance_records_org_id_organizations_id_fk foreign key (org_id) references organizations(id) on delete cascade
);
create index attendance_user_date_idx on attendance_records (user_id,date);
create unique index attendance_one_open_per_day on attendance_records (user_id,date) where clocked_out is null;

create table customers (
  id text primary key not null,
  org_id text not null,
  name text collate names not null,
  short_name text not null,
  city text not null,
  color text not null,
  initials text not null,
  agent_via text,
  constraint customers_org_id_organizations_id_fk foreign key (org_id) references organizations(id) on delete cascade
);
create index customers_org_id_idx on customers (org_id);

create table documents (
  id text primary key not null,
  entry_id text,
  org_id text not null,
  user_id text not null,
  filename text not null,
  mime_type text not null,
  size integer not null,
  created_at integer not null,
  project_id text,
  constraint documents_entry_id_time_entries_id_fk foreign key (entry_id) references time_entries(id) on delete cascade,
  constraint documents_org_id_organizations_id_fk foreign key (org_id) references organizations(id) on delete cascade,
  constraint documents_user_id_users_id_fk foreign key (user_id) references users(id) on delete cascade,
  constraint documents_project_id_projects_id_fk foreign key (project_id) references projects(id) on delete cascade,
  constraint documents_owner_check check (entry_id is not null or project_id is not null)
);
create index documents_entry_id_idx on documents (entry_id);
create index documents_org_project_idx on documents (org_id,project_id);

create table holiday_regions (
  id text primary key not null,
  country_code text not null,
  country_name text collate names not null,
  subdivision_code text,
  subdivision_name text collate names,
  last_synced_at integer,
  created_at integer not null
);

create table holiday_sync_config (
  id text primary key not null,
  cron_schedule text default '0 2 * * 0' not null,
  is_active boolean default false not null,
  years_ahead integer default 2 not null,
  last_run_at integer,
  last_run_status text,
  last_run_message text,
  claimed_slot_at integer,
  updated_at integer not null
);

create table imported_holidays (
  id text primary key not null,
  region_id text not null,
  date text not null,
  name text not null,
  type text default 'public' not null,
  constraint imported_holidays_region_id_holiday_regions_id_fk foreign key (region_id) references holiday_regions(id) on delete cascade
);
create unique index imported_holidays_region_date_name on imported_holidays (region_id,date,name);

create table org_holiday_regions (
  org_id text not null,
  region_id text not null,
  constraint org_holiday_regions_org_id_organizations_id_fk foreign key (org_id) references organizations(id) on delete cascade,
  constraint org_holiday_regions_region_id_holiday_regions_id_fk foreign key (region_id) references holiday_regions(id) on delete cascade,
  constraint org_holiday_regions_org_id_region_id_pk primary key(org_id,region_id)
);

create table organizations (
  id text primary key not null,
  name text collate names not null,
  slug text not null,
  weekly_hours_target real default 40 not null,
  work_days text default '[1,2,3,4,5]' not null,
  logo_path text,
  primary_color text default '#2B6CB0' not null,
  secondary_color text default '#3D5A73' not null,
  kind text default 'team' not null,
  screenshots_enabled boolean default false not null,
  default_locale text default 'de' not null,
  created_at integer not null,
  uploads_enabled boolean,
  leave_approval boolean default true not null,
  leave_carryover_until text default '03-31' not null,
  default_leave_days real,
  agent_access boolean default false not null,
  agent_write_window_max integer default 14 not null,
  constraint organizations_slug_unique unique(slug)
);

create table projects (
  id text primary key not null,
  org_id text not null,
  title text collate names not null,
  customer_id text,
  status text not null,
  budget_hours real not null,
  billable boolean default true not null,
  lead text,
  description text default '' not null,
  agent_via text,
  constraint projects_org_id_organizations_id_fk foreign key (org_id) references organizations(id) on delete cascade,
  constraint projects_customer_id_customers_id_fk foreign key (customer_id) references customers(id) on delete set null,
  constraint projects_lead_users_id_fk foreign key (lead) references users(id) on delete set null
);
create index projects_org_id_idx on projects (org_id);

create table screenshots (
  id text primary key not null,
  user_id text not null,
  org_id text not null,
  project_id text,
  captured_at integer not null,
  width integer not null,
  height integer not null,
  size integer not null,
  constraint screenshots_user_id_users_id_fk foreign key (user_id) references users(id) on delete cascade,
  constraint screenshots_org_id_organizations_id_fk foreign key (org_id) references organizations(id) on delete cascade,
  constraint screenshots_project_id_projects_id_fk foreign key (project_id) references projects(id) on delete set null
);
create index screenshots_org_user_idx on screenshots (org_id,user_id);

create table sessions (
  id text primary key not null,
  user_id text not null,
  expires_at integer not null,
  created_at integer not null,
  constraint sessions_user_id_users_id_fk foreign key (user_id) references users(id) on delete cascade
);

create table time_entries (
  id text primary key not null,
  user_id text not null,
  project_id text not null,
  activity_id text,
  date integer not null,
  started_at integer not null,
  duration_sec integer not null,
  description text default '' not null,
  billable boolean default true not null,
  transferred boolean default false not null,
  version integer default 0 not null,
  agent_via text,
  constraint time_entries_user_id_users_id_fk foreign key (user_id) references users(id),
  constraint time_entries_project_id_projects_id_fk foreign key (project_id) references projects(id),
  constraint time_entries_activity_id_activities_id_fk foreign key (activity_id) references activities(id) on delete set null
);
create index time_entries_user_id_idx on time_entries (user_id);
create index time_entries_project_id_idx on time_entries (project_id);
create index time_entries_date_idx on time_entries (date);

create table users (
  id text primary key not null,
  email text not null,
  username text not null,
  first_name text collate names not null,
  last_name text collate names not null,
  password_hash text not null,
  role text not null default 'member',
  account_kind text default 'team' not null,
  org_id text,
  initials text not null,
  color text not null,
  job_title text default '' not null,
  weekly_hours_target real,
  onboarding_completed_at integer,
  locale text,
  created_at integer not null,
  updated_at integer not null,
  is_superadmin boolean default false not null,
  notification_prefs text default '{}' not null,
  disabled_at integer,
  constraint users_email_unique unique(email),
  constraint users_username_unique unique(username),
  constraint users_org_id_organizations_id_fk foreign key (org_id) references organizations(id) on delete set null
);
create index users_org_id_idx on users (org_id);

create table work_absences (
  id text primary key not null,
  org_id text not null,
  user_id text,
  date integer not null,
  type text not null,
  half_day boolean default false not null,
  note text default '' not null,
  created_at integer not null,
  constraint work_absences_org_id_organizations_id_fk foreign key (org_id) references organizations(id) on delete cascade,
  constraint work_absences_user_id_users_id_fk foreign key (user_id) references users(id) on delete cascade
);

create table work_time_contracts (
  id text primary key not null,
  user_id text not null,
  org_id text not null,
  valid_from integer not null,
  weekly_hours_target real not null,
  note text default '' not null,
  created_at integer not null,
  leave_days_per_year real,
  work_days text,
  employer text default '' not null,
  constraint work_time_contracts_user_id_users_id_fk foreign key (user_id) references users(id) on delete cascade,
  constraint work_time_contracts_org_id_organizations_id_fk foreign key (org_id) references organizations(id) on delete cascade
);

create table active_timers (
  user_id text primary key not null,
  org_id text not null,
  project_id text not null,
  activity_id text,
  description text default '' not null,
  state text not null,
  started_at integer not null,
  segment_started_at integer,
  accumulated_ms integer default 0 not null,
  version integer default 1 not null,
  updated_at integer not null,
  billable boolean,
  segments text default '[]' not null,
  undo text,
  constraint active_timers_user_id_users_id_fk foreign key (user_id) references users(id) on delete cascade,
  constraint active_timers_project_id_projects_id_fk foreign key (project_id) references projects(id) on delete cascade,
  constraint active_timers_activity_id_activities_id_fk foreign key (activity_id) references activities(id) on delete set null,
  constraint active_timers_org_id_organizations_id_fk foreign key (org_id) references organizations(id) on delete cascade
);

create table memberships (
  user_id text not null,
  org_id text not null,
  role text not null,
  created_at integer not null,
  constraint memberships_user_id_org_id_pk primary key(user_id,org_id),
  constraint memberships_user_id_users_id_fk foreign key (user_id) references users(id) on delete cascade,
  constraint memberships_org_id_organizations_id_fk foreign key (org_id) references organizations(id) on delete cascade
);
create index memberships_org_id_idx on memberships (org_id);

create table notifications (
  id text primary key not null,
  user_id text not null,
  org_id text,
  type text not null,
  data text default '{}' not null,
  link text,
  dedupe_key text,
  read_at integer,
  created_at integer not null,
  constraint notifications_user_id_users_id_fk foreign key (user_id) references users(id) on delete cascade,
  constraint notifications_org_id_organizations_id_fk foreign key (org_id) references organizations(id) on delete cascade
);
create index notifications_user_created_idx on notifications (user_id,created_at);
create unique index notifications_user_dedupe_idx on notifications (user_id,dedupe_key);

create table org_invites (
  id text primary key not null,
  org_id text not null,
  token text not null,
  email text,
  role text not null,
  label text default '' not null,
  created_by text,
  created_at integer not null,
  expires_at integer,
  max_uses integer,
  use_count integer default 0 not null,
  revoked_at integer,
  declined_at integer,
  constraint org_invites_token_unique unique(token),
  constraint org_invites_org_id_organizations_id_fk foreign key (org_id) references organizations(id) on delete cascade,
  constraint org_invites_created_by_users_id_fk foreign key (created_by) references users(id) on delete set null
);
create index org_invites_org_id_idx on org_invites (org_id);
create index org_invites_email_idx on org_invites (email);

create table platform_settings (
  key text primary key not null,
  value text not null,
  updated_at integer not null
);

create table leave_adjustments (
  id text primary key not null,
  user_id text not null,
  org_id text not null,
  year integer not null,
  kind text not null,
  days real not null,
  effective_on integer,
  note text default '' not null,
  created_by text,
  created_at integer not null,
  constraint leave_adjustments_user_id_users_id_fk foreign key (user_id) references users(id) on delete cascade,
  constraint leave_adjustments_org_id_organizations_id_fk foreign key (org_id) references organizations(id) on delete cascade,
  constraint leave_adjustments_created_by_users_id_fk foreign key (created_by) references users(id) on delete set null
);
create index leave_adjustments_org_user_year_idx on leave_adjustments (org_id,user_id,year);

create table leave_years (
  user_id text not null,
  org_id text not null,
  year integer not null,
  override_days real,
  override_note text default '' not null,
  carry_in real,
  carryover_until text,
  updated_by text,
  updated_at integer not null,
  constraint leave_years_user_id_org_id_year_pk primary key(user_id,org_id,year),
  constraint leave_years_user_id_users_id_fk foreign key (user_id) references users(id) on delete cascade,
  constraint leave_years_org_id_organizations_id_fk foreign key (org_id) references organizations(id) on delete cascade,
  constraint leave_years_updated_by_users_id_fk foreign key (updated_by) references users(id) on delete set null
);

create table leaves (
  id text primary key not null,
  org_id text not null,
  user_id text not null,
  date_from integer not null,
  date_to integer not null,
  half_start boolean default false not null,
  half_end boolean default false not null,
  status text not null,
  note text default '' not null,
  decision_note text default '' not null,
  decided_by text,
  decided_at integer,
  created_by text,
  created_at integer not null,
  updated_at integer not null,
  version integer default 1 not null,
  constraint leaves_range_check check (date_to >= date_from),
  constraint leaves_org_id_organizations_id_fk foreign key (org_id) references organizations(id) on delete cascade,
  constraint leaves_user_id_users_id_fk foreign key (user_id) references users(id) on delete cascade,
  constraint leaves_decided_by_users_id_fk foreign key (decided_by) references users(id) on delete set null,
  constraint leaves_created_by_users_id_fk foreign key (created_by) references users(id) on delete set null
);
create index leaves_org_user_from_idx on leaves (org_id,user_id,date_from);
create index leaves_org_status_idx on leaves (org_id,status);

create table special_days (
  id text primary key not null,
  org_id text not null,
  user_id text,
  kind text not null,
  half_day boolean default false not null,
  date_from integer not null,
  date_to integer not null,
  yearly boolean default false not null,
  note text default '' not null,
  created_by text,
  created_at integer not null,
  constraint special_days_range_check check (date_to >= date_from),
  constraint special_days_yearly_check check (not yearly or date_to = date_from),
  constraint special_days_org_id_organizations_id_fk foreign key (org_id) references organizations(id) on delete cascade,
  constraint special_days_user_id_users_id_fk foreign key (user_id) references users(id) on delete cascade,
  constraint special_days_created_by_users_id_fk foreign key (created_by) references users(id) on delete set null
);
create index special_days_org_from_idx on special_days (org_id,date_from);

create table recording_modes (
  id text primary key not null,
  org_id text not null,
  model_id text,
  valid_from integer not null,
  mode text not null,
  created_by text,
  created_at integer not null,
  constraint recording_modes_mode_check check (mode in ('entries', 'clock')),
  constraint recording_modes_org_id_organizations_id_fk foreign key (org_id) references organizations(id) on delete cascade,
  constraint recording_modes_model_id_work_models_id_fk foreign key (model_id) references work_models(id) on delete cascade,
  constraint recording_modes_created_by_users_id_fk foreign key (created_by) references users(id) on delete set null
);
create unique index recording_modes_org_from_idx on recording_modes (org_id,valid_from) where model_id is null;
create unique index recording_modes_model_from_idx on recording_modes (model_id,valid_from) where model_id is not null;

create table work_assignments (
  id text primary key not null,
  org_id text not null,
  user_id text not null,
  valid_from integer not null,
  model_id text,
  mode text,
  created_by text,
  created_at integer not null,
  constraint work_assignments_mode_check check (mode is null or mode in ('entries', 'clock')),
  constraint work_assignments_org_id_organizations_id_fk foreign key (org_id) references organizations(id) on delete cascade,
  constraint work_assignments_user_id_users_id_fk foreign key (user_id) references users(id) on delete cascade,
  constraint work_assignments_model_id_work_models_id_fk foreign key (model_id) references work_models(id) on delete restrict,
  constraint work_assignments_created_by_users_id_fk foreign key (created_by) references users(id) on delete set null
);
create unique index work_assignments_org_user_from_idx on work_assignments (org_id,user_id,valid_from);
create index work_assignments_org_model_idx on work_assignments (org_id,model_id);

create table work_models (
  id text primary key not null,
  org_id text not null,
  name text collate names not null,
  weekly_hours real,
  work_days text,
  leave_days real,
  created_by text,
  created_at integer not null,
  updated_at integer not null,
  constraint work_models_org_id_organizations_id_fk foreign key (org_id) references organizations(id) on delete cascade,
  constraint work_models_created_by_users_id_fk foreign key (created_by) references users(id) on delete set null
);
create unique index work_models_org_name_idx on work_models (org_id, name collate nocase_unicode);

create table api_keys (
  id text primary key not null,
  user_id text not null,
  org_id text not null,
  name text not null,
  lookup text not null,
  secret_hash text not null,
  scopes text not null,
  write_window_days integer default 14 not null,
  expires_at integer not null,
  created_at integer not null,
  last_used_at integer,
  revoked_at integer,
  write_window_unlimited boolean default false not null,
  constraint api_keys_lookup_unique unique(lookup),
  constraint api_keys_user_id_users_id_fk foreign key (user_id) references users(id) on delete cascade,
  constraint api_keys_org_id_organizations_id_fk foreign key (org_id) references organizations(id) on delete cascade
);
create index api_keys_user_created_idx on api_keys (user_id,created_at);

create table entry_changes (
  seq integer primary key autoincrement,
  op_id text not null,
  entry_id text not null,
  user_id text not null,
  org_id text not null,
  kind text not null,
  at integer not null,
  actor_id text,
  via text not null,
  key_id text,
  revert_of text,
  before text,
  after text,
  constraint entry_changes_kind_check check (kind in ('created', 'updated', 'deleted')),
  constraint entry_changes_user_id_users_id_fk foreign key (user_id) references users(id) on delete cascade,
  constraint entry_changes_org_id_organizations_id_fk foreign key (org_id) references organizations(id) on delete cascade,
  constraint entry_changes_actor_id_users_id_fk foreign key (actor_id) references users(id) on delete set null,
  constraint entry_changes_key_id_api_keys_id_fk foreign key (key_id) references api_keys(id) on delete set null
);
create index entry_changes_user_seq_idx on entry_changes (user_id,seq);
create index entry_changes_entry_seq_idx on entry_changes (entry_id,seq);
create index entry_changes_op_idx on entry_changes (op_id);
create index entry_changes_key_at_idx on entry_changes (key_id,at);

create table mcp_requests (
  key_id text not null,
  request_id text not null,
  tool text not null,
  result text,
  created_at integer not null,
  constraint mcp_requests_key_id_request_id_pk primary key(key_id,request_id),
  constraint mcp_requests_key_id_api_keys_id_fk foreign key (key_id) references api_keys(id) on delete cascade
);
create index mcp_requests_key_created_idx on mcp_requests (key_id,created_at);

create table agent_report_jobs (
  id integer primary key autoincrement,
  report_id text not null,
  action text not null,
  body text,
  attempts integer default 0 not null,
  next_at integer not null,
  last_error text,
  created_at integer not null,
  constraint agent_report_jobs_report_id_agent_reports_id_fk foreign key (report_id) references agent_reports(id) on delete cascade,
  constraint agent_report_jobs_action_check check (action in ('create', 'append', 'attach', 'comment', 'close', 'reopen'))
);
create index agent_report_jobs_next_idx on agent_report_jobs (next_at);
create index agent_report_jobs_report_idx on agent_report_jobs (report_id,id);

create table agent_report_sends (
  id text primary key not null,
  report_id text not null,
  key_id text,
  request_id text not null,
  at integer not null,
  repeat boolean not null,
  reopened boolean default false not null,
  text text,
  tool text,
  arguments text,
  result text,
  answer text not null,
  constraint agent_report_sends_report_id_agent_reports_id_fk foreign key (report_id) references agent_reports(id) on delete cascade,
  constraint agent_report_sends_key_id_api_keys_id_fk foreign key (key_id) references api_keys(id) on delete set null
);
create unique index agent_report_sends_key_request_idx on agent_report_sends (key_id,request_id);
create index agent_report_sends_key_at_idx on agent_report_sends (key_id,at);
create index agent_report_sends_report_at_idx on agent_report_sends (report_id,at);

create table agent_reports (
  id text not null unique,
  number integer primary key autoincrement not null,
  source text default 'agent' not null,
  kind text not null,
  title text not null,
  title_key text not null,
  text text not null,
  tool text,
  arguments text,
  result text,
  status text default 'open' not null,
  note text,
  closed_at integer,
  closed_by text,
  user_id text,
  key_id text,
  org_id text,
  person_name text not null,
  org_name text,
  key_name text,
  key_prefix text,
  client text not null,
  app_version text not null,
  count integer default 1 not null,
  created_at integer not null,
  last_at integer not null,
  gitea_issue integer,
  gitea_url text,
  page text,
  browser text,
  screenshot_type text,
  screenshot_size integer,
  postgate_ticket text,
  postgate_number integer,
  postgate_deleted_at integer,
  constraint agent_reports_kind_check check (kind in ('bug', 'idea', 'note')),
  constraint agent_reports_status_check check (status in ('open', 'done', 'discarded')),
  constraint agent_reports_source_check check (source in ('agent', 'person')),
  constraint agent_reports_closed_by_users_id_fk foreign key (closed_by) references users(id) on delete set null,
  constraint agent_reports_user_id_users_id_fk foreign key (user_id) references users(id) on delete set null,
  constraint agent_reports_key_id_api_keys_id_fk foreign key (key_id) references api_keys(id) on delete set null,
  constraint agent_reports_org_id_organizations_id_fk foreign key (org_id) references organizations(id) on delete set null
);
create index agent_reports_status_last_idx on agent_reports (status,last_at);
create index agent_reports_user_created_idx on agent_reports (user_id,created_at);
create index agent_reports_key_title_idx on agent_reports (key_id,title_key);
create index agent_reports_closed_idx on agent_reports (closed_at);
create index agent_reports_gitea_issue_idx on agent_reports (gitea_issue);
create index agent_reports_postgate_ticket_idx on agent_reports (postgate_ticket);

create table agent_timer_ops (
  op_id text primary key not null,
  user_id text not null,
  org_id text not null,
  key_id text,
  kind text not null,
  previous text,
  after_version integer,
  at integer not null,
  constraint agent_timer_ops_user_id_users_id_fk foreign key (user_id) references users(id) on delete cascade,
  constraint agent_timer_ops_org_id_organizations_id_fk foreign key (org_id) references organizations(id) on delete cascade,
  constraint agent_timer_ops_key_id_api_keys_id_fk foreign key (key_id) references api_keys(id) on delete set null
);
create index agent_timer_ops_user_at_idx on agent_timer_ops (user_id,at);

create table master_data_changes (
  seq integer primary key autoincrement,
  op_id text not null,
  org_id text not null,
  entity text not null,
  row_id text not null,
  kind text not null,
  at integer not null,
  actor_id text,
  via text not null,
  key_id text,
  revert_of text,
  before text,
  after text,
  constraint master_data_changes_entity_check check (entity in ('customer', 'project', 'activity')),
  constraint master_data_changes_kind_check check (kind in ('created', 'updated', 'deleted')),
  constraint master_data_changes_org_id_organizations_id_fk foreign key (org_id) references organizations(id) on delete cascade,
  constraint master_data_changes_actor_id_users_id_fk foreign key (actor_id) references users(id) on delete set null,
  constraint master_data_changes_key_id_api_keys_id_fk foreign key (key_id) references api_keys(id) on delete set null
);
create index master_data_changes_row_idx on master_data_changes (entity,row_id,seq);
create index master_data_changes_op_idx on master_data_changes (op_id);
create index master_data_changes_org_seq_idx on master_data_changes (org_id,seq);
create index master_data_changes_key_at_idx on master_data_changes (key_id,at);

create table agent_report_updates (
  id integer primary key autoincrement,
  report_id text not null,
  seq integer not null,
  kind text not null,
  status text,
  text text,
  author text,
  issue_url text,
  at integer not null,
  constraint agent_report_updates_kind_check check (kind in ('reply', 'status', 'forwarded', 'deleted')),
  constraint agent_report_updates_report_id_agent_reports_id_fk foreign key (report_id) references agent_reports(id) on delete cascade
);
create index agent_report_updates_report_at_idx on agent_report_updates (report_id,at);

create table rate_counters (
  key text primary key not null,
  count integer not null,
  expires_at integer not null
);
create index rate_counters_expires_at_idx on rate_counters (expires_at);

