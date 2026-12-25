-- The functions of the frame (ADR-0009 §2.3, §3.3, §4.1). They run with the rights of bidcad_rules, which ignores row
-- security, so they are short, have a fixed search_path, and nobody may call them unless a line below says so.

grant usage on schema bidcad to bidcad_app, bidcad_auth, bidcad_rules, bidcad_backup;
grant select on memberships, subscriptions, seats, drawing_rights to bidcad_rules;
-- Only for `for share`: PostgreSQL asks for the right to update a column before it locks a row. No function changes it.
grant update (created_at) on memberships, subscriptions, seats to bidcad_rules;
grant select, update on sessions, ai_connections, oauth_requests to bidcad_rules;
grant select, insert, update, delete
  on drawings, drawing_leases, drawing_ops, drawing_history, drawing_versions, version_files, uploads, blobs, storage_growth
  to bidcad_rules;
grant select, insert on audit_log to bidcad_rules;
grant select, update on tenants to bidcad_rules;
grant create on schema bidcad to bidcad_rules;
set local role bidcad_rules;

-- ---------------------------------------------------------------- who asks, and where

-- Set by the server for one transaction. Not set is null, and null matches no row.
create function tenant() returns uuid language sql stable set search_path = bidcad, pg_temp
  as $$ select nullif(current_setting('bidcad.tenant', true), '')::uuid $$;
create function account() returns uuid language sql stable set search_path = bidcad, pg_temp
  as $$ select nullif(current_setting('bidcad.account', true), '')::uuid $$;
create function session() returns uuid language sql stable set search_path = bidcad, pg_temp
  as $$ select nullif(current_setting('bidcad.session', true), '')::uuid $$;

-- May the person who asks do this, as the holder of a drawing or as the owner of the workspace? It reads membership,
-- seat, payment and the session itself and believes nobody else.
create function may(act text, rel text) returns boolean
  language sql stable security definer set search_path = bidcad, pg_temp
as $$
  select exists (
    select 1 from memberships m
      join sessions l       on l.id = session() and l.account_id = m.account_id and l.ended_at is null
      join subscriptions s  on s.tenant_id = m.tenant_id
      join drawing_rights r on r.action = act and r.relation = rel and r.status = s.status
       and r.seat = exists (select 1 from seats p where p.tenant_id = m.tenant_id and p.account_id = m.account_id)
     where m.tenant_id = tenant() and m.account_id = account() and m.ended_at is null
       and (rel = 'holder' or m.role = 'owner'))
$$;

-- The role of the person who asks, for the policy of the log. Nothing else may depend on it: rights are in `may`.
create function my_role() returns text
  language sql stable security definer set search_path = bidcad, pg_temp
as $$
  select m.role from memberships m
    join sessions l on l.id = session() and l.account_id = m.account_id and l.ended_at is null
   where m.tenant_id = tenant() and m.account_id = account() and m.ended_at is null
$$;

-- ---------------------------------------------------------------- what closes a pen

-- Closes pens: of a workspace, narrowed to an account, a drawing, or both. What is on its way has `grace` left; a pen
-- that closes already never gets more. For the functions of these files only. Whoever changes the holder of drawings
-- calls it first: pen before drawing is the order of all locks.
create function close_pens(of_tenant uuid, of_account uuid, of_drawing uuid, grace interval) returns void
  language plpgsql security definer set search_path = bidcad, pg_temp
as $$
begin
  perform 1 from drawing_leases
    where tenant_id = of_tenant
      and (of_account is null or account_id = of_account) and (of_drawing is null or drawing_id = of_drawing)
    order by drawing_id for update;
  update drawing_leases set state = 'closing', closes_at = least(closes_at, clock_timestamp() + grace)
    where tenant_id = of_tenant
      and (of_account is null or account_id = of_account) and (of_drawing is null or drawing_id = of_drawing);
end
$$;

-- Whatever takes away the right to write closes the pen in the same transaction, whoever changes the row.
create function seat_changed() returns trigger
  language plpgsql security definer set search_path = bidcad, pg_temp
as $$
begin
  if old.account_id is not null and (tg_op = 'DELETE' or new.account_id is distinct from old.account_id) then
    perform close_pens(old.tenant_id, old.account_id, null, interval '5 seconds');
  end if;
  return null;
end
$$;

create function membership_changed() returns trigger
  language plpgsql security definer set search_path = bidcad, pg_temp
as $$
begin
  if tg_op = 'DELETE' or new.role is distinct from old.role or new.ended_at is distinct from old.ended_at then
    perform close_pens(old.tenant_id, old.account_id, null, interval '5 seconds');
  end if;
  return null;
end
$$;

create function subscription_changed() returns trigger
  language plpgsql security definer set search_path = bidcad, pg_temp
as $$
begin
  if tg_op = 'DELETE' or (new.status is distinct from old.status
       and not exists (select 1 from drawing_rights where status = new.status and action = 'edit')) then
    perform close_pens(old.tenant_id, null, null, interval '5 seconds');
  end if;
  return null;
end
$$;

create function holder_changed() returns trigger
  language plpgsql security definer set search_path = bidcad, pg_temp
as $$
begin
  if new.holder_id is distinct from old.holder_id then
    perform close_pens(old.tenant_id, null, old.id, interval '5 seconds');
  end if;
  return null;
end
$$;

-- ---------------------------------------------------------------- the end of a session

-- The one way in which a session ends (§2.3): session, AI, pen and uploads in one step. A session that has ended
-- already is left alone, with one exception: a reason of safety also takes back the seconds an earlier end had left.
create function end_session(of_session uuid, reason text,
                            out ended boolean, out append_until timestamptz, out upload_until timestamptz)
  language plpgsql security definer set search_path = bidcad, pg_temp
as $$
declare
  safety constant boolean := reason in ('recovered', 'not_me', 'two_copies', 'by_us');
  held record;
begin
  update sessions set ended_at = now(), end_reason = reason where id = of_session and ended_at is null;
  ended := found;
  if not ended and not coalesce(safety, false) then
    return;
  end if;

  -- The AI stops, and a sign-in that was allowed here and not fetched yet is dead.
  update ai_connections set active_session = null where active_session = of_session;
  update oauth_requests set expires_at = least(expires_at, now()) where session_id = of_session and used_at is null;

  append_until := clock_timestamp() + case when safety then interval '0' else interval '5 seconds' end;
  upload_until := clock_timestamp() + case when safety then interval '0' else interval '10 minutes' end;
  for held in select tenant_id, account_id, drawing_id from drawing_leases
               where session_id = of_session order by tenant_id, drawing_id loop
    perform close_pens(held.tenant_id, held.account_id, held.drawing_id, append_until - clock_timestamp());
  end loop;
  update uploads set finish_by = least(finish_by, upload_until),
                     state = case when safety then 'refused' else state end
    where session_id = of_session and state = 'open';
end
$$;

-- ---------------------------------------------------------------- who may call what

revoke all on function tenant(), account(), session(), may(text, text), my_role(),
  close_pens(uuid, uuid, uuid, interval), seat_changed(), membership_changed(), subscription_changed(), holder_changed(),
  end_session(uuid, text) from public;
grant execute on function tenant(), account(), session() to bidcad_app, bidcad_auth;
grant execute on function may(text, text), my_role() to bidcad_app;
grant execute on function end_session(uuid, text) to bidcad_auth;
-- Only to make the triggers below. A function that returns a trigger cannot be called by hand.
grant execute on function seat_changed(), membership_changed(), subscription_changed(), holder_changed() to bidcad_owner;

reset role;
revoke create on schema bidcad from bidcad_rules;

create trigger seat_closes_pen after update or delete on seats for each row execute function seat_changed();
create trigger membership_closes_pen after update or delete on memberships for each row execute function membership_changed();
create trigger payment_closes_pen after update or delete on subscriptions for each row execute function subscription_changed();
create trigger holder_closes_pen after update of holder_id on drawings for each row execute function holder_changed();
