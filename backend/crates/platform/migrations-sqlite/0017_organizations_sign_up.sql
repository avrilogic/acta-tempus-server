-- specs/023. The number of people an organisation may have when it differs from
-- the platform's; 0 = unlimited, empty = the platform's number.
alter table organizations add column seats integer;
-- Codes sent by mail: for a sign-up and for a new password. Only their hashes.
create table mail_codes (
  purpose text not null,
  email text not null,
  code_hash text not null,
  tries integer default 0 not null,
  expires_at integer not null,
  constraint mail_codes_purpose_email_pk primary key (purpose, email)
);
