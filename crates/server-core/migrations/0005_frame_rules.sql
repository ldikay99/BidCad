-- The functions of the frame (ADR-0009 §2.3, §3.3, §4.1). They run with the rights of bidcad_rules, which ignores row
-- security, so they are short, have a fixed search_path, and nobody may call them unless a line below says so.

grant usage on schema bidcad to bidcad_app, bidcad_auth, bidcad_rules, bidcad_backup;
grant select on memberships, subscriptions, seats, drawing_rights to bidcad_rules;
-- Only to lock rows: PostgreSQL asks for the right to update a column first. No function changes it.
grant update (created_at) on memberships, subscriptions, seats to bidcad_rules;
-- Of these only the columns that are used below and in 0007.
grant select (id, account_id, ended_at), update (ended_at, end_reason) on sessions to bidcad_rules;
grant select (active_session), update (active_session) on ai_connections to bidcad_rules;
grant select (session_id, used_at, expires_at), update (expires_at) on oauth_requests to bidcad_rules;
grant select (id, mail, mail_confirmed_at), update (created_at) on accounts to bidcad_rules;
grant select (hash, tenant_id, seat_id, mail, role, invited_by, expires_at, accepted_at, void_at, created_at), update (accepted_at, void_at)
  on invites to bidcad_rules;
grant select (id, tenant_id, purpose, state, seats, period_start, period_end), update (created_at) on payment_orders to bidcad_rules;
grant select, insert, update, delete
  on drawings, drawing_leases, drawing_ops, drawing_history, drawing_versions, version_files, uploads, blobs, storage_growth
  to bidcad_rules;
grant select, insert on audit_log to bidcad_rules;
grant select (id, storage_used), update (storage_used) on tenants to bidcad_rules;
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

-- For the role for accounts, companies and payments: the workspace of this transaction, but only if the person who asks
-- belongs to it. Naming a workspace is not enough. Whoever joins or founds one belongs to it from the statement after that.
-- Nobody asks: a job, or a message of the payment provider. They say so (`bidcad.nobody` = 'on', for one transaction), and
-- then the workspace counts as it is. A request in which the person was forgotten does not say so and gets nothing.
create function nobody() returns boolean language sql stable set search_path = bidcad, pg_temp
  as $$ select account() is null and coalesce(current_setting('bidcad.nobody', true), '') = 'on' $$;
create function here() returns uuid
  language sql stable security definer set search_path = bidcad, pg_temp
as $$
  select tenant() where nobody()
    or exists (select 1 from memberships where tenant_id = tenant() and account_id = account() and ended_at is null)
$$;
-- The same for what only the owner may touch: money, and the name of the company.
create function owned() returns uuid
  language sql stable security definer set search_path = bidcad, pg_temp
as $$
  select tenant() where nobody()
    or exists (select 1 from memberships where tenant_id = tenant() and account_id = account() and ended_at is null and role = 'owner')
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

-- Another holder has 5 seconds, a drawing in the bin takes nothing more. This is the net below: whoever does either calls
-- close_pens first, or it has the drawing and waits for a pen whose record waits for the drawing.
create function drawing_changed() returns trigger
  language plpgsql security definer set search_path = bidcad, pg_temp
as $$
begin
  if new.deleted_at is not null and old.deleted_at is null then
    perform close_pens(old.tenant_id, null, old.id, interval '0');
  elsif new.holder_id is distinct from old.holder_id then
    perform close_pens(old.tenant_id, null, old.id, interval '5 seconds');
  end if;
  return null;
end
$$;

-- Puts a drawing in the bin or takes it out again. The server cannot write that column: the pen has to go first.
create function bin_drawing(of_drawing uuid, away boolean) returns boolean
  language plpgsql security definer set search_path = bidcad, pg_temp
as $$
declare
  mine boolean;
  everything boolean;
begin
  -- The right is asked when nobody can take it away any more, in the order of all locks, as `take_pen` does it.
  perform 1 from subscriptions where tenant_id = tenant() for share;
  perform 1 from sessions where id = session() and account_id = account() and ended_at is null for share;
  perform 1 from memberships where tenant_id = tenant() and account_id = account() and ended_at is null for share;
  perform 1 from seats where tenant_id = tenant() and account_id = account() for share;
  mine := may('edit', 'holder');
  everything := may('edit', 'owner');
  perform 1 from drawings where tenant_id = tenant() and id = of_drawing and removed_at is null
    and ((mine and holder_id = account()) or everything);
  if not found then return false; end if;
  if away then perform close_pens(tenant(), null, of_drawing, interval '0'); end if;
  -- Asked again: the holder may have changed while this waited for the pen.
  update drawings set deleted_at = case when away then coalesce(deleted_at, now()) end
    where tenant_id = tenant() and id = of_drawing and removed_at is null and ((mine and holder_id = account()) or everything);
  return found;
end
$$;

-- ---------------------------------------------------------------- the end of a session

-- The one way in which a session ends (§2.3): session, AI, pen and uploads in one step. A session that has ended
-- already is left alone, with one exception: a reason of safety also takes back the seconds an earlier end had left.
-- Together with a change of people or seats it comes after lock_people() (0007), which locks the session before the
-- membership. The other way round it stands against that person's own work, so it is refused.
create function end_session(of_session uuid, reason text,
                            out ended boolean, out append_until timestamptz, out upload_until timestamptz)
  language plpgsql security definer set search_path = bidcad, pg_temp
as $$
declare
  safety constant boolean := reason in ('recovered', 'not_me', 'two_copies', 'by_us');
  held record;
  locked constant text := coalesce(current_setting('bidcad.locked', true), '');
begin
  if locked <> '' and exists (select 1 from sessions where id = of_session and position('/' || account_id in locked) = 0) then
    raise exception 'lock_people() was called without the person of this session' using errcode = '55000';
  end if;
  perform set_config('bidcad.ended', 'on', true);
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

revoke all on function tenant(), account(), session(), may(text, text), nobody(), here(), owned(), my_role(),
  close_pens(uuid, uuid, uuid, interval), seat_changed(), membership_changed(), subscription_changed(), drawing_changed(),
  bin_drawing(uuid, boolean),
  end_session(uuid, text) from public;
grant execute on function tenant(), account(), session() to bidcad_app, bidcad_auth;
grant execute on function may(text, text), my_role(), bin_drawing(uuid, boolean) to bidcad_app;
grant execute on function nobody(), here(), owned() to bidcad_auth;
grant execute on function end_session(uuid, text) to bidcad_auth;
-- Only to make the triggers below. A function that returns a trigger cannot be called by hand.
grant execute on function seat_changed(), membership_changed(), subscription_changed(), drawing_changed() to bidcad_owner;

reset role;
revoke create on schema bidcad from bidcad_rules;

create trigger seat_closes_pen after update or delete on seats for each row execute function seat_changed();
create trigger membership_closes_pen after update or delete on memberships for each row execute function membership_changed();
create trigger payment_closes_pen after update or delete on subscriptions for each row execute function subscription_changed();
create trigger drawing_closes_pen after update of holder_id, deleted_at on drawings for each row execute function drawing_changed();
