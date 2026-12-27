-- What the program keeps for somebody whom it sends to another page, until they
-- are back with the token: a row is taken out once (docu/seats.md).
create table tickets (
  id text primary key not null,
  purpose text not null,
  content text not null,
  expires_at integer not null
);
