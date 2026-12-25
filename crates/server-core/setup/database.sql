-- Prepares one empty database for the migrations. Run once in it, by the administrator, after roles.sql.
do $$
begin
  execute format('revoke all on database %I from public', current_database());
  execute format('grant connect on database %I to bidcad_owner, bidcad_app, bidcad_auth, bidcad_backup', current_database());
  -- The list of applied migrations then lies in our schema too.
  execute format('alter role bidcad_owner in database %I set search_path = bidcad, pg_temp', current_database());
end
$$;
revoke all on schema public from public;
create schema if not exists bidcad authorization bidcad_owner;
-- Lets a constraint refuse two overlapping periods of one workspace. Nobody else uses anything of it.
create schema if not exists ext;
create extension if not exists btree_gist with schema ext;

-- PostgreSQL lets everybody call a new function. Not here: a forgotten revoke must not open one.
alter default privileges for role bidcad_owner, bidcad_rules revoke execute on functions from public;
