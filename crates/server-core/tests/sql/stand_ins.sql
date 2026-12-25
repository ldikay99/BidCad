-- Stand-ins for two functions that another piece builds (P15.5b), only as much of them as ADR-0009 §3.3 fixes: which
-- rows they lock and what they look at. They show that what the frame does to pen and session holds against them.
create schema stand_in;
grant usage on schema stand_in to bidcad_app;
grant usage, create on schema stand_in to bidcad_rules;
grant usage on schema test to bidcad_rules;
set role bidcad_rules;

create function stand_in.take_pen(d uuid, new_pen bytea) returns boolean
  language plpgsql security definer set search_path = bidcad, pg_temp
as $$
begin
  -- In the one order of all locks: company, session, membership, seat, pen, drawing. Whatever ends one of them waits
  -- here, or is waited for and seen.
  perform 1 from subscriptions where tenant_id = tenant() for share;
  perform 1 from sessions where id = session() and account_id = account() and ended_at is null for share;
  if not found then return false; end if;
  perform 1 from memberships where tenant_id = tenant() and account_id = account() and ended_at is null for share;
  if not found then return false; end if;
  perform 1 from seats where tenant_id = tenant() and account_id = account() for share;
  if not found or not may('edit', 'holder') then return false; end if;
  insert into drawing_leases (tenant_id, drawing_id, account_id, session_id, tab, pen_hash)
    values (tenant(), d, account(), session(), 'tab', sha256(new_pen))
    on conflict (tenant_id, drawing_id) do update
      set account_id = excluded.account_id, session_id = excluded.session_id, pen_hash = excluded.pen_hash, state = 'open', closes_at = null
      where drawing_leases.state = 'closing' and drawing_leases.closes_at <= clock_timestamp();
  if not found then return false; end if;
  perform 1 from drawings where tenant_id = tenant() and id = d and deleted_at is null
    and (holder_id = account() or may('edit', 'owner')) for share;
  if not found then raise exception 'not your drawing' using errcode = '42501'; end if;
  return true;
end
$$;

create function stand_in.append(d uuid, pen bytea, base bigint) returns bigint
  language plpgsql security definer set search_path = bidcad, pg_temp
as $$
declare
  head bigint;
begin
  perform 1 from drawing_leases
    where tenant_id = tenant() and drawing_id = d and session_id = session() and pen_hash = sha256(pen)
      and (state = 'open' or (state = 'closing' and clock_timestamp() < closes_at))
    for share;
  if not found then return null; end if;
  update drawings set head_seq = head_seq + 1 where tenant_id = tenant() and id = d and head_seq = base returning head_seq into head;
  return head;
end
$$;

revoke all on function stand_in.take_pen(uuid, bytea), stand_in.append(uuid, bytea, bigint) from public;
grant execute on function stand_in.take_pen(uuid, bytea), stand_in.append(uuid, bytea, bigint) to bidcad_app;
reset role;
