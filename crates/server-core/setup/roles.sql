-- The five roles of BidCad (ADR-0009 §4.1). Run once for each PostgreSQL instance, by its administrator, and again
-- without harm. No passwords here: whoever installs sets them (`\password bidcad_app`), never in the repository.
do $$
declare
  r text;
begin
  foreach r in array array['bidcad_owner', 'bidcad_app', 'bidcad_auth', 'bidcad_rules', 'bidcad_backup'] loop
    if not exists (select from pg_roles where rolname = r) then
      execute format('create role %I', r);
    end if;
  end loop;
end
$$;

-- Owns the tables and runs the migrations. Never used by the running server.
alter role bidcad_owner  with login   nosuperuser nocreatedb nocreaterole noreplication nobypassrls;
-- The two roles of the running server.
alter role bidcad_app    with login   nosuperuser nocreatedb nocreaterole noreplication nobypassrls;
alter role bidcad_auth   with login   nosuperuser nocreatedb nocreaterole noreplication nobypassrls;
-- Owns the functions of the files *_rules.sql. Nobody can log in as it.
alter role bidcad_rules  with nologin nosuperuser nocreatedb nocreaterole noreplication bypassrls;
-- Reads everything, for the copy before a change of the structure.
alter role bidcad_backup with login   nosuperuser nocreatedb nocreaterole noreplication bypassrls;

-- The migrations make functions in the name of bidcad_rules. The owner does not carry its rights by itself.
grant bidcad_rules to bidcad_owner with inherit false, set true;
