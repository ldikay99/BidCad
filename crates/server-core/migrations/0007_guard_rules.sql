-- What a row may become, whoever writes it (ADR-0009 §2.3, §6, §7). The policies of 0006 say which rows a person reaches,
-- these guards what may be done with them. They hold for the roles of the server and for the functions of the files
-- *_rules.sql. The administrator and the migrations are free.
--
-- 42501: this person may not. 23514: this must not happen at all.

grant create on schema bidcad to bidcad_rules;
set local role bidcad_rules;

-- The role of the person who asks. The row stays as it is until this transaction ends, so nobody acts with a role that is
-- being taken away.
create function asking(of_tenant uuid) returns text
  language sql security definer set search_path = bidcad, pg_temp
as $$ select role from memberships where tenant_id = of_tenant and account_id = account() and ended_at is null for share $$;

create function refuse(why text, code text default '42501') returns void
  language plpgsql set search_path = bidcad, pg_temp
as $$ begin raise exception '%', why using errcode = code; end $$;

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
      return new;
    end if;
    -- An invitation to this very address, for this role, from somebody who may still give it. It is used up here.
    for invited in
      select i.hash, i.invited_by from invites i join accounts a on lower(a.mail) = lower(i.mail)
       where a.id = new.account_id and a.mail_confirmed_at is not null and i.tenant_id = new.tenant_id and i.role = new.role
         and i.accepted_at is null and i.void_at is null and i.expires_at > now()
       order by i.created_at desc, i.hash
    loop
      perform 1 from memberships where tenant_id = new.tenant_id and account_id = invited.invited_by and ended_at is null
        and (role = 'owner' or (role = 'administrator' and new.role = 'member')) for share;
      continue when not found;
      perform 1 from invites where hash = invited.hash and accepted_at is null and void_at is null for no key update;
      continue when not found;
      update invites set accepted_at = now() where hash = invited.hash;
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
  my := coalesce(asking(old.tenant_id), 'nobody');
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
  end if;
  return new;
end
$$;

-- ---------------------------------------------------------------- seats

create function guard_seat() returns trigger
  language plpgsql security definer set search_path = bidcad, pg_temp
as $$
declare
  nobody constant boolean := account() is null;   -- the payment, or a job
  my text;
  its text;
begin
  my := coalesce(asking(coalesce(new.tenant_id, old.tenant_id)), 'nobody');

  if tg_op = 'DELETE' then
    if not (my = 'owner' or (nobody and coalesce(old.ends_at <= now(), false))) then
      perform refuse('only the owner gives a seat up, and it goes when its time is over');
    end if;
    return old;
  end if;

  if tg_op = 'INSERT' then
    if not (my = 'owner' or nobody) then
      perform refuse('only the owner buys seats');
    end if;
    if not exists (select 1 from payment_orders where tenant_id = new.tenant_id and id = new.order_id and state in ('paid', 'applied')) then
      perform refuse('a seat comes with a paid order', '23514');
    end if;
    if new.account_id is not null and not exists (
         select 1 from memberships where tenant_id = new.tenant_id and account_id = new.account_id and ended_at is null and role = 'owner') then
      perform refuse('a new seat is free, or the owner''s');
    end if;
    return new;
  end if;

  if (new.id, new.tenant_id, new.created_at) is distinct from (old.id, old.tenant_id, old.created_at) then
    perform refuse('a seat stays in its workspace');
  end if;
  if new.account_id is not distinct from old.account_id then
    if not (my = 'owner' or nobody) then
      perform refuse('only the owner changes what a seat is');
    end if;
    return new;
  end if;

  if old.account_id is not null then
    select role into its from memberships where tenant_id = old.tenant_id and account_id = old.account_id and ended_at is null;
    if not (my = 'owner' or (my = 'administrator' and (coalesce(its, 'member') = 'member' or old.account_id = account()))) then
      perform refuse('not a seat of yours to take');
    end if;
  end if;
  if new.account_id is not null then
    select role into its from memberships where tenant_id = new.tenant_id and account_id = new.account_id and ended_at is null for share;
    if not found then
      perform refuse('a seat is for somebody of this workspace');
    end if;
    if not (my = 'owner'
            or (my = 'administrator' and (its = 'member' or new.account_id = account()))
            or (nobody and its = 'owner' and old.account_id is null)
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

  my := coalesce(asking(new.tenant_id), 'nobody');
  if tg_op = 'INSERT' then
    if new.invited_by is distinct from account() or not (my = 'owner' or (my = 'administrator' and new.role = 'member')) then
      perform refuse('not an invitation of yours to write');
    end if;
    if new.accepted_at is not null or new.void_at is not null or new.expires_at > now() + interval '7 days' then
      perform refuse('an invitation starts open and lives 7 days', '23514');
    end if;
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
  if new.void_at is distinct from old.void_at
     and not (my = 'owner' or (my = 'administrator' and old.role = 'member') or old.invited_by = account()) then
    perform refuse('not an invitation of yours to withdraw');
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

-- An order that was paid is a document. Its state only goes forward, and what was given back is never taken back.
create function keep_order() returns trigger
  language plpgsql set search_path = bidcad, pg_temp
as $$
begin
  if new.state is distinct from old.state and (old.state, new.state) not in (
       ('open', 'paid'), ('open', 'failed'), ('open', 'cancelled'),
       ('failed', 'open'), ('failed', 'paid'), ('failed', 'cancelled'),
       ('paid', 'applied'), ('paid', 'given_back'),
       ('applied', 'disputed'), ('applied', 'given_back'),
       ('disputed', 'applied'), ('disputed', 'given_back')) then
    perform refuse(format('an order never goes from %s to %s', old.state, new.state), '23514');
  end if;
  if new.given_back_cents < old.given_back_cents then
    perform refuse('what was given back stays given back', '23514');
  end if;
  if old.state not in ('open', 'failed', 'cancelled') then
    if (new.id, new.tenant_id, new.purpose, new.price_id, new.seats, new.net_cents, new.currency, new.period_start, new.period_end,
        new.provider_payment, new.created_at)
       is distinct from (old.id, old.tenant_id, old.purpose, old.price_id, old.seats, old.net_cents, old.currency, old.period_start,
        old.period_end, old.provider_payment, old.created_at) then
      perform refuse('a paid order is not rewritten', '23514');
    end if;
    -- The provider may say them only after the payment, and then once.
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

revoke all on function asking(uuid), refuse(text, text), guard_membership(), guard_seat(), guard_invite(), keep_blocked(), keep_order(),
  holder_is_there(), session_is_live() from public;
-- The two guards without special rights call it in the name of the server.
grant execute on function refuse(text, text) to bidcad_auth;
grant execute on function guard_membership(), guard_seat(), guard_invite(), keep_blocked(), keep_order(), holder_is_there(), session_is_live()
  to bidcad_owner;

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
create trigger keep_order before update on payment_orders for each row
  when (current_user in ('bidcad_app', 'bidcad_auth', 'bidcad_rules')) execute function keep_order();
create trigger holder_is_there before insert on drawings for each row
  when (new.holder_id is not null) execute function holder_is_there();
create trigger session_is_live before insert or update of active_session on ai_connections for each row
  when (new.active_session is not null) execute function session_is_live('active_session');
create trigger session_is_live before insert or update of session_id on oauth_requests for each row
  when (new.session_id is not null) execute function session_is_live('session_id');
