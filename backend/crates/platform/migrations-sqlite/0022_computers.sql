-- specs/025: programs on a computer of a person that give out its day, and what agents
-- ask them. Both are of the moment: a computer says every 45 seconds that it is there, a
-- question with its answer lives for seconds.
create table computers (
  key_id text primary key not null references api_keys(id) on delete cascade,
  seen_at integer not null
);
create table computer_questions (
  id text primary key not null,
  key_id text not null references api_keys(id) on delete cascade,
  day text not null,
  asked_by text not null,
  taken_at integer,
  answer text,
  expires_at integer not null
);
create index computer_questions_key_idx on computer_questions (key_id);
