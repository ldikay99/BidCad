-- Stand-ins for functions that another piece builds (P15.5b), only as much of them as ADR-0009 §3.3 fixes: which
-- rows they lock and what they look at. They show that what the frame does to pen and session holds against them.
create schema stand_in;
grant usage on schema stand_in to bidcad_app, bidcad_auth;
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
  update drawings set head_seq = head_seq + 1, head_step = head_step + 1, head_digest = decode(lpad(to_hex(base + 1), 16, '0'), 'hex')
    where tenant_id = tenant() and id = d and deleted_at is null and head_seq = base returning head_seq into head;
  if not found then return null; end if;
  -- The insert asks for a key lock on drawing, account and session, as the real one does.
  insert into drawing_ops (tenant_id, drawing_id, seq, step, format, before, after, command, label, author, session_id, journal, position, body, made_at)
    select tenant(), d, head, head_step, 1, decode(lpad(to_hex(base), 16, '0'), 'hex'), head_digest, 'line', 'Line', account(), session(),
           test.id('journal'), base, '\x7b7d', now()
      from drawings where tenant_id = tenant() and id = d;
  return head;
end
$$;

-- The first half of `append` or `finish_upload`, so that a test can do something between the halves.
create function stand_in.hold_pen(d uuid) returns boolean
  language plpgsql security definer set search_path = bidcad, pg_temp
as $$
begin
  perform 1 from drawing_leases where tenant_id = tenant() and drawing_id = d and session_id = session() for share;
  return found;
end
$$;
create function stand_in.hold_upload(u uuid) returns boolean
  language plpgsql security definer set search_path = bidcad, pg_temp
as $$
begin
  perform 1 from uploads where tenant_id = tenant() and id = u and session_id = session() for no key update;
  return found;
end
$$;

-- Passing on: the receiver first, then the pen as it has to be, or without it.
create function stand_in.pass_on(d uuid, somebody uuid, pen_first boolean) returns text
  language plpgsql security definer set search_path = bidcad, pg_temp
as $$
begin
  perform lock_people(array[somebody, (select holder_id from drawings where tenant_id = tenant() and id = d)]);
  if pen_first then perform close_pens(tenant(), null, d, interval '5 seconds'); end if;
  update drawings set holder_id = somebody where tenant_id = tenant() and id = d;
  return 'done';
end
$$;

revoke all on all functions in schema stand_in from public;
grant execute on function stand_in.take_pen(uuid, bytea), stand_in.append(uuid, bytea, bigint), stand_in.hold_pen(uuid), stand_in.hold_upload(uuid)
  to bidcad_app;
grant execute on function stand_in.pass_on(uuid, uuid, boolean) to bidcad_auth;
reset role;
