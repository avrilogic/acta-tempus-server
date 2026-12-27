-- specs/024: where the program is that got this key by signing in, its host or '' for
-- one on the person's own computer. Empty for a key made by hand.
alter table api_keys add column program text;
