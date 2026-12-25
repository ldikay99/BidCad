-- What a row may become, whoever writes it (ADR-0009 §2.3, §6, §7). The policies of 0006 say which rows a person reaches,
-- these guards what may be done with them. They hold for the roles of the server and for the functions of the files
-- *_rules.sql. The administrator and the migrations are free.
--
-- 42501: this person may not. 23514: this must not happen at all.

grant create on schema bidcad to bidcad_rules;
set local role bidcad_rules;

create function refuse(why text, code text default '42501') returns void
  language plpgsql set search_path = bidcad, pg_temp
as $$ begin raise exception '%', why using errcode = code; end $$;

-- ---------------------------------------------------------------- everybody concerned, at once

-- Who changes people, seats, invitations or the holder of a drawing calls this first, with everybody it concerns; the
-- person who asks is added by itself. It locks their accounts (no login meanwhile), their sessions and their memberships,
-- each in one order, so two such changes never stand against each other or against the work of these people: the second
-- waits here and then sees what the first did. After it end_session(), then the change. It says who belongs, with which
-- role. The guards refuse whoever forgot it (55000), and so does a second call that brings somebody new.
create function lock_people(others uuid[]) returns table (person uuid, its_role text)
  language plpgsql security definer set search_path = bidcad, pg_temp
as $$
declare
  workspace constant uuid := here();
  everybody constant uuid[] := array_remove(array_append(others, account()), null);
  already constant text := coalesce(current_setting('bidcad.locked', true), '');
begin
  if workspace is null then
    perform refuse('not a workspace of yours');
  end if;
  if already <> '' and exists (select 1 from unnest(everybody) u where position(workspace || '/' || u in already) = 0) then
    perform refuse('everybody is locked at once, at the beginning', '55000');
  end if;
  if already = '' and coalesce(current_setting('bidcad.ended', true), '') = 'on' then
    perform refuse('lock_people() comes before end_session()', '55000');
  end if;
  perform 1 from accounts where id = any (everybody) order by id for share;
  perform 1 from sessions where account_id = any (everybody) and ended_at is null order by account_id for no key update;
  perform 1 from memberships where tenant_id = workspace and account_id = any (everybody) and ended_at is null
    order by id for no key update;
  -- Sent away while this waited.
  if here() is null then
    perform refuse('not a workspace of yours any more');
  end if;
  perform mark_locked(workspace, u) from unnest(everybody) u;
  return query select m.account_id, m.role from memberships m
    where m.tenant_id = workspace and m.account_id = any (everybody) and m.ended_at is null;
end
$$;

-- The note that lock_people() was called, for this transaction. It finds a forgotten call and proves nothing: the guards
-- lock the rows they rely on themselves, which costs nothing when that was done.
create function mark_locked(of_tenant uuid, who uuid) returns void
  language sql set search_path = bidcad, pg_temp
as $$ select set_config('bidcad.locked', concat_ws(' ', nullif(current_setting('bidcad.locked', true), ''), of_tenant || '/' || who), true) $$;

create function need_lock(of_tenant uuid, who uuid) returns void
  language plpgsql set search_path = bidcad, pg_temp
as $$
begin
  if who is not null and position(of_tenant || '/' || who in coalesce(current_setting('bidcad.locked', true), '')) = 0 then
    perform refuse('lock_people() comes first, with everybody concerned', '55000');
  end if;
end
$$;

-- Who puts seats in calls this first, before lock_people(): a message of the payment provider has the order and wants the
-- people. Everything about the payment of a workspace goes one after the other from here on. It says how the order stands.
create function lock_order(of_order uuid) returns text
  language plpgsql security definer set search_path = bidcad, pg_temp
as $$
declare
  workspace constant uuid := owned();
  already constant text := coalesce(current_setting('bidcad.locked_orders', true), '');
  its text;
begin
  if workspace is null then
    perform refuse('not a workspace of yours');
  end if;
  if position(of_order::text in already) = 0 and coalesce(current_setting('bidcad.locked', true), '') <> '' then
    perform refuse('lock_order() comes before lock_people()', '55000');
  end if;
  select state into its from payment_orders where tenant_id = workspace and id = of_order for no key update;
  perform 1 from subscriptions where tenant_id = workspace for no key update;
  perform set_config('bidcad.locked_orders', concat_ws(' ', nullif(already, ''), of_order), true);
  return its;
end
$$;

-- The role of a person, which nobody can take away until this transaction ends. Null for who does not belong here.
create function role_of(of_tenant uuid, who uuid) returns text
  language plpgsql security definer set search_path = bidcad, pg_temp
as $$
declare
  its text;
begin
  perform need_lock(of_tenant, who);
  select role into its from memberships where tenant_id = of_tenant and account_id = who and ended_at is null for share;
  return its;
end
$$;

-- ---------------------------------------------------------------- who belongs, with which role

create function guard_membership() returns trigger
  language plpgsql security definer set search_path = bidcad, pg_temp
as $$
declare
  my text;
  invited record;
begin
  if tg_op = 'DELETE' then
    perform refuse('a membership ends and is never removed');
  end if;

  if tg_op = 'INSERT' then
    if new.account_id is distinct from account() or new.ended_at is not null then
      perform refuse('a person joins by themselves');
    end if;
    if new.role = 'owner' then
      if exists (select 1 from memberships where tenant_id = new.tenant_id) then
        perform refuse('only an empty workspace gets its first owner');
      end if;
      -- This row is new and ours, so it counts as locked.
      perform mark_locked(new.tenant_id, new.account_id);
      return new;
    end if;
    -- An invitation to this very address, for this role, from somebody who may still give it. It is used up here.
    for invited in
      select i.hash, i.invited_by from invites i join accounts a on lower(a.mail) = lower(i.mail)
       where a.id = new.account_id and a.mail_confirmed_at is not null and i.tenant_id = new.tenant_id and i.role = new.role
         and i.accepted_at is null and i.void_at is null and i.expires_at > now()
         -- Only one written after the last goodbye brings somebody back.
         and i.created_at > coalesce((select max(m.ended_at) from memberships m
                                       where m.tenant_id = new.tenant_id and m.account_id = new.account_id), '-infinity')
       order by i.created_at desc, i.hash
    loop
      perform 1 from memberships where tenant_id = new.tenant_id and account_id = invited.invited_by and ended_at is null
        and (role = 'owner' or (role = 'administrator' and new.role = 'member')) for share;
      continue when not found;
      perform 1 from invites where hash = invited.hash and accepted_at is null and void_at is null for no key update;
      continue when not found;
      update invites set accepted_at = now() where hash = invited.hash;
      perform mark_locked(new.tenant_id, new.account_id);
      return new;
    end loop;
    perform refuse('nobody invited this person');
  end if;

  if (new.id, new.tenant_id, new.account_id, new.created_at) is distinct from (old.id, old.tenant_id, old.account_id, old.created_at) then
    perform refuse('a membership stays with its person');
  end if;
  if old.ended_at is not null and new is distinct from old then
    perform refuse('an ended membership never comes back');
  end if;
  if new is not distinct from old then return new; end if;
  my := coalesce(role_of(old.tenant_id, account()), 'nobody');
  perform need_lock(old.tenant_id, old.account_id);
  if new.role is distinct from old.role and (my <> 'owner' or 'owner' in (old.role, new.role)) then
    perform refuse('only the owner changes roles, and never the one of the owner');
  end if;
  if new.ended_at is not null then
    if not (my = 'owner' or (my = 'administrator' and (old.role = 'member' or old.account_id = account()))) then
      perform refuse('not a person of yours');
    end if;
    if old.role = 'owner' and exists (select 1 from memberships where tenant_id = old.tenant_id and id <> old.id and ended_at is null) then
      perform refuse('the owner leaves last');
    end if;
    -- The time of the goodbye is ours, and nothing that was written to this person before it counts any more. What they
    -- wrote themselves goes with them.
    new.ended_at := clock_timestamp();
    perform 1 from invites where tenant_id = old.tenant_id and accepted_at is null and void_at is null
      and (invited_by = old.account_id or lower(mail) = (select lower(a.mail) from accounts a where a.id = old.account_id))
      order by hash for no key update;
    update invites set void_at = now() where tenant_id = old.tenant_id and accepted_at is null and void_at is null
      and (invited_by = old.account_id or lower(mail) = (select lower(a.mail) from accounts a where a.id = old.account_id));
  end if;
  return new;
end
$$;

-- ---------------------------------------------------------------- seats

create function guard_seat() returns trigger
  language plpgsql security definer set search_path = bidcad, pg_temp
as $$
declare
  a_job constant boolean := nobody();
  my text;
  its text;
  bought integer;
begin
  my := coalesce(role_of(coalesce(new.tenant_id, old.tenant_id), account()), 'nobody');
  if tg_op = 'DELETE' then perform need_lock(old.tenant_id, old.account_id); end if;

  if tg_op = 'DELETE' then
    if not (my = 'owner' or (a_job and coalesce(old.ends_at <= now(), false))) then
      perform refuse('only the owner gives a seat up, and it goes when its time is over');
    end if;
    return old;
  end if;

  if tg_op = 'INSERT' then
    if not (my = 'owner' or a_job) then
      perform refuse('only the owner buys seats');
    end if;
    if new.order_id is not null and position(new.order_id::text in coalesce(current_setting('bidcad.locked_orders', true), '')) = 0 then
      perform refuse('lock_order() comes first', '55000');
    end if;
    -- As many as were paid for, also when two are put in at once.
    select seats into bought from payment_orders
      where tenant_id = new.tenant_id and id = new.order_id and state in ('paid', 'applied') for no key update;
    if not found or bought <= (select count(*) from seats where tenant_id = new.tenant_id and order_id = new.order_id) then
      perform refuse('a seat comes with an order that paid for it', '23514');
    end if;
    -- And in the whole workspace no more than is paid for today. Seats that are there stay until somebody takes them.
    select coalesce(sum(seats), 0) into bought from payment_orders
      where tenant_id = new.tenant_id and state in ('paid', 'applied') and period_start <= now() and period_end > now();
    if bought <= (select count(*) from seats where tenant_id = new.tenant_id) then
      perform refuse('all seats that are paid for today are there', '23514');
    end if;
    if new.account_id is not null and role_of(new.tenant_id, new.account_id) is distinct from 'owner' then
      perform refuse('a new seat is free, or the owner''s');
    end if;
    return new;
  end if;

  if (new.id, new.tenant_id, new.order_id, new.created_at) is distinct from (old.id, old.tenant_id, old.order_id, old.created_at) then
    perform refuse('a seat stays in its workspace and with its order');
  end if;
  if new.account_id is not distinct from old.account_id then
    if not (my = 'owner' or a_job) then
      perform refuse('only the owner changes what a seat is');
    end if;
    return new;
  end if;

  if old.account_id is not null then
    its := role_of(old.tenant_id, old.account_id);
    if not (my = 'owner' or (my = 'administrator' and (coalesce(its, 'member') = 'member' or old.account_id = account()))) then
      perform refuse('not a seat of yours to take');
    end if;
  end if;
  if new.account_id is not null then
    its := role_of(new.tenant_id, new.account_id);
    if its is null then
      perform refuse('a seat is for somebody of this workspace');
    end if;
    if not (my = 'owner'
            or (my = 'administrator' and (its = 'member' or new.account_id = account()))
            or (a_job and its = 'owner' and old.account_id is null)
            -- Who joins takes the free seat that the invitation names, in the same transaction.
            or (new.account_id = account() and old.account_id is null and exists (
                  select 1 from invites i join accounts a on lower(a.mail) = lower(i.mail)
                   where a.id = account() and a.mail_confirmed_at is not null and i.tenant_id = new.tenant_id and i.seat_id = new.id
                     and i.accepted_at = now()))) then
      perform refuse('not a seat of yours to give');
    end if;
  end if;
  return new;
end
$$;

-- ---------------------------------------------------------------- invitations

create function guard_invite() returns trigger
  language plpgsql security definer set search_path = bidcad, pg_temp
as $$
declare
  my text;
begin
  if tg_op = 'DELETE' then
    if old.accepted_at is null and old.void_at is null and old.expires_at > now() then
      perform refuse('an invitation that counts is withdrawn, not removed');
    end if;
    return old;
  end if;

  if tg_op = 'INSERT' then
    my := coalesce(role_of(new.tenant_id, account()), 'nobody');
    if new.invited_by is distinct from account() or not (my = 'owner' or (my = 'administrator' and new.role = 'member')) then
      perform refuse('not an invitation of yours to write');
    end if;
    if new.accepted_at is not null or new.void_at is not null or new.expires_at > now() + interval '7 days' then
      perform refuse('an invitation starts open and lives 7 days', '23514');
    end if;
    -- The new one replaces the older one to this address. An administrator does not replace one that is not theirs to give.
    perform 1 from invites where tenant_id = new.tenant_id and lower(mail) = lower(new.mail) and accepted_at is null and void_at is null
      order by hash for no key update;
    if my <> 'owner' and exists (select 1 from invites where tenant_id = new.tenant_id and lower(mail) = lower(new.mail)
         and role <> 'member' and accepted_at is null and void_at is null and expires_at > now()) then
      perform refuse('the owner invited this address for another role');
    end if;
    update invites set void_at = now()
      where tenant_id = new.tenant_id and lower(mail) = lower(new.mail) and accepted_at is null and void_at is null;
    return new;
  end if;

  if (new.hash, new.tenant_id, new.seat_id, new.mail, new.role, new.invited_by, new.expires_at, new.created_at)
     is distinct from (old.hash, old.tenant_id, old.seat_id, old.mail, old.role, old.invited_by, old.expires_at, old.created_at) then
    perform refuse('an invitation is not rewritten');
  end if;
  if (old.accepted_at is not null or old.void_at is not null) and new is distinct from old then
    perform refuse('an invitation that is over stays over');
  end if;
  if new.accepted_at is distinct from old.accepted_at and (old.expires_at <= now() or not exists (
       select 1 from accounts where id = account() and mail_confirmed_at is not null and lower(mail) = lower(old.mail))) then
    perform refuse('an invitation is accepted by the address it was written to');
  end if;
  -- Deeper than one: a goodbye, or a newer invitation, withdraws it.
  if new.void_at is distinct from old.void_at and pg_trigger_depth() = 1 then
    my := coalesce(role_of(new.tenant_id, account()), 'nobody');
    if not (my = 'owner' or (my = 'administrator' and old.role = 'member') or old.invited_by = account()) then
      perform refuse('not an invitation of yours to withdraw');
    end if;
  end if;
  return new;
end
$$;

-- ---------------------------------------------------------------- money

-- We ended it, so only we begin it again, by hand (docs/legal/README.md, N10).
create function keep_blocked() returns trigger
  language plpgsql set search_path = bidcad, pg_temp
as $$
begin
  if old.status = 'blocked' and new.status is distinct from 'blocked' then
    perform refuse('blocked: no payment and no program lifts it');
  end if;
  return new;
end
$$;

-- A workspace is active, or has its days after a failed payment, for a period that an order paid for, and for no other.
create function keep_period() returns trigger
  language plpgsql security definer set search_path = bidcad, pg_temp
as $$
declare
  other_period boolean;
begin
  if tg_op = 'INSERT' then
    if new.status <> 'pending' or new.seats <> 0 or num_nonnulls(new.period_start, new.period_end) <> 0 then
      perform refuse('a workspace begins without a payment', '23514');
    end if;
    return new;
  end if;
  other_period := (new.period_start, new.period_end) is distinct from (old.period_start, old.period_end);
  if ((new.status = 'active' and (old.status <> 'active' or other_period))
      or (new.status = 'payment_failed' and (old.status not in ('active', 'payment_failed') or other_period)))
     and not exists (
       select 1 from payment_orders where tenant_id = new.tenant_id and purpose in ('first', 'renewal') and state in ('paid', 'applied')
          and period_start = new.period_start and period_end = new.period_end and period_end > now()) then
    perform refuse('no order paid for this period', '23514');
  end if;
  return new;
end
$$;

-- An order begins open and empty, goes forward only, and never becomes open again. From the step in which it is paid on it
-- is a document.
create function keep_order() returns trigger
  language plpgsql set search_path = bidcad, pg_temp
as $$
declare
  unpaid constant text[] := array['open', 'failed', 'cancelled', 'expired'];
begin
  if tg_op = 'INSERT' then
    if new.state <> 'open' or new.provider_payment is not null or new.given_back_cents <> 0 then
      perform refuse('an order begins open, without a payment', '23514');
    end if;
    return new;
  end if;

  if new.state is distinct from old.state and (old.state, new.state) not in (
       ('open', 'paid'), ('open', 'failed'), ('open', 'cancelled'), ('open', 'expired'),
       ('failed', 'paid'), ('failed', 'cancelled'), ('expired', 'paid'),
       ('paid', 'applied'), ('paid', 'disputed'), ('applied', 'disputed'), ('disputed', 'applied'),
       ('paid', 'given_back'), ('applied', 'given_back'), ('disputed', 'given_back'), ('given_back', 'disputed'),
       -- A second charge that went back leaves its trace here, with its number.
       ('failed', 'given_back'), ('cancelled', 'given_back'), ('expired', 'given_back')) then
    perform refuse(format('an order never goes from %s to %s', old.state, new.state), '23514');
  end if;
  if new.state = 'applied' and old.state = 'disputed' and new.given_back_cents >= new.total_cents then
    perform refuse('what went back in full is not applied again', '23514');
  end if;
  if new.given_back_cents < old.given_back_cents then
    perform refuse('what was given back stays given back', '23514');
  end if;
  -- The trace of a charge is neither erased nor replaced, whatever became of the order.
  if old.provider_payment is not null and new.provider_payment is distinct from old.provider_payment then
    perform refuse('the number of a payment stays', '23514');
  end if;
  -- Also in the step that pays it: what was shown is what is paid.
  if not (old.state = any (unpaid) and new.state = any (unpaid)) then
    if (new.id, new.tenant_id, new.purpose, new.price_id, new.seats, new.net_cents, new.currency, new.period_start, new.period_end,
        new.payable_until, new.bill_name, new.bill_street, new.bill_city, new.bill_state, new.bill_zip, new.bill_country, new.created_at)
       is distinct from (old.id, old.tenant_id, old.purpose, old.price_id, old.seats, old.net_cents, old.currency, old.period_start,
        old.period_end, old.payable_until, old.bill_name, old.bill_street, old.bill_city, old.bill_state, old.bill_zip, old.bill_country,
        old.created_at) then
      perform refuse('a paid order is not rewritten', '23514');
    end if;
    -- The provider may say them only with the payment or after it, and then once.
    if old.total_cents is not null and (new.tax_cents, new.total_cents) is distinct from (old.tax_cents, old.total_cents) then
      perform refuse('tax and total of a paid order stay', '23514');
    end if;
  end if;
  return new;
end
$$;

-- ---------------------------------------------------------------- what must not outlive a person or a session

-- A drawing begins with somebody who is there. Waits for a goodbye that is under way, and then sees it.
create function holder_is_there() returns trigger
  language plpgsql security definer set search_path = bidcad, pg_temp
as $$
begin
  perform 1 from memberships where tenant_id = new.tenant_id and account_id = new.holder_id and ended_at is null for share;
  if not found then
    perform refuse('the holder does not belong to this workspace');
  end if;
  return new;
end
$$;

-- A drawing is passed on to somebody who is there and stays until this is done. It is locked already when this looks, so
-- whoever passes it on locked the receiver before, with lock_people().
create function receiver_is_there() returns trigger
  language plpgsql security definer set search_path = bidcad, pg_temp
as $$
begin
  if role_of(new.tenant_id, new.holder_id) is null then
    perform refuse('the receiver does not belong to this workspace');
  end if;
  return new;
end
$$;

-- "Go on" and "Allow" count for a session that is alive. The argument is the column. Whoever calls locks the session
-- first, `for share`, because the end of a session has it before it comes here.
create function session_is_live() returns trigger
  language plpgsql security definer set search_path = bidcad, pg_temp
as $$
begin
  perform 1 from sessions where id = (to_jsonb(new) ->> tg_argv[0])::uuid and ended_at is null for share;
  if not found then
    perform refuse('that session has ended');
  end if;
  return new;
end
$$;

revoke all on function refuse(text, text), lock_people(uuid[]), lock_order(uuid), mark_locked(uuid, uuid), need_lock(uuid, uuid),
  role_of(uuid, uuid), guard_membership(), guard_seat(), guard_invite(), keep_blocked(), keep_period(), keep_order(), holder_is_there(),
  receiver_is_there(), session_is_live()
  from public;
-- The two guards without special rights call `refuse` in the name of the server.
grant execute on function refuse(text, text), lock_people(uuid[]), lock_order(uuid) to bidcad_auth;
grant execute on function guard_membership(), guard_seat(), guard_invite(), keep_blocked(), keep_period(), keep_order(), holder_is_there(),
  receiver_is_there(), session_is_live() to bidcad_owner;

reset role;
revoke create on schema bidcad from bidcad_rules;

create trigger guard before insert or update or delete on memberships for each row
  when (current_user in ('bidcad_app', 'bidcad_auth', 'bidcad_rules')) execute function guard_membership();
create trigger guard before insert or update or delete on seats for each row
  when (current_user in ('bidcad_app', 'bidcad_auth', 'bidcad_rules')) execute function guard_seat();
create trigger guard before insert or update or delete on invites for each row
  when (current_user in ('bidcad_app', 'bidcad_auth', 'bidcad_rules')) execute function guard_invite();
create trigger keep_blocked before update of status on subscriptions for each row
  when (current_user in ('bidcad_app', 'bidcad_auth', 'bidcad_rules')) execute function keep_blocked();
-- After keep_blocked: triggers run by name.
create trigger keep_period before insert or update on subscriptions for each row
  when (current_user in ('bidcad_app', 'bidcad_auth', 'bidcad_rules')) execute function keep_period();
create trigger keep_order before insert or update on payment_orders for each row
  when (current_user in ('bidcad_app', 'bidcad_auth', 'bidcad_rules')) execute function keep_order();
create trigger holder_is_there before insert on drawings for each row
  when (new.holder_id is not null) execute function holder_is_there();
create trigger receiver_is_there before update of holder_id on drawings for each row
  when (new.holder_id is not null and new.holder_id is distinct from old.holder_id and current_user in ('bidcad_app', 'bidcad_auth', 'bidcad_rules'))
  execute function receiver_is_there();
create trigger session_is_live before insert or update of active_session on ai_connections for each row
  when (new.active_session is not null) execute function session_is_live('active_session');
create trigger session_is_live before insert or update of session_id on oauth_requests for each row
  when (new.session_id is not null) execute function session_is_live('session_id');
