-- specs/020 FR-011: whoever left an organisation or was removed comes back with an
-- invitation only, whatever its sign-in provider says.
create table former_memberships (
  user_id text not null references users(id) on delete cascade,
  org_id text not null references organizations(id) on delete cascade,
  ended_at integer not null,
  constraint former_memberships_pk primary key (user_id, org_id)
);
create index former_memberships_org_idx on former_memberships (org_id);
