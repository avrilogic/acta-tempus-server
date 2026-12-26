-- The API key a file came with; empty for what a person attached. Taking back an
-- agent's booking removes its own files along and stops at a person's.
alter table documents add column key_id text
  constraint documents_key_id_api_keys_id_fk references api_keys(id) on delete set null;
