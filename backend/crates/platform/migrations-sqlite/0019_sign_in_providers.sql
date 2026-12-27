-- specs/020, steps 2 and 3: signing in with an OpenID Connect provider.
create table org_providers (
  org_id text primary key not null references organizations(id) on delete cascade,
  label text not null,
  issuer text not null,
  client_id text not null,
  client_secret text not null,
  tested_at integer,
  enabled boolean default false not null,
  required boolean default false not null,
  updated_by text references users(id) on delete set null,
  updated_at integer not null
);
-- Who is who at a provider; without an organisation it is that of the installation.
create table identities (
  id text primary key not null,
  org_id text references organizations(id) on delete cascade,
  issuer text not null,
  subject text not null,
  user_id text not null references users(id) on delete cascade,
  created_at integer not null
);
create unique index identities_person_idx on identities (coalesce(org_id, ''), issuer, subject);
create index identities_user_idx on identities (user_id);
-- Opened by the provider of this organisation: the session opens nothing else.
alter table sessions add column scope_org_id text references organizations(id) on delete cascade;
-- Which providers a session of the whole account has been to as well.
create table session_proofs (
  session_id text not null references sessions(id) on delete cascade,
  org_id text not null references organizations(id) on delete cascade,
  until integer not null,
  constraint session_proofs_pk primary key (session_id, org_id)
);
