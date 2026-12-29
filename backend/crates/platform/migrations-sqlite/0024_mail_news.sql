-- specs/027: news also by mail. An address gets mail once its owner has shown that it
-- is theirs, with a code.
alter table users add column email_confirmed_at integer;
-- News that somebody wants by mail only is not in the list. Its mail: "atOnce", "daily"
-- until the mail of the day tells it, "told" after that, or none.
alter table notifications add column listed boolean default true not null;
alter table notifications add column mail text;
create index notifications_daily_idx on notifications (created_at) where mail = 'daily';
-- Mails until the mail server has taken them. The address is looked up when one goes out.
create table mails (
  id text primary key not null,
  user_id text not null references users(id) on delete cascade,
  letter text not null,
  tries integer default 0 not null,
  next_at integer not null,
  expires_at integer not null
);
create index mails_next_idx on mails (next_at);
create index mails_user_idx on mails (user_id);
