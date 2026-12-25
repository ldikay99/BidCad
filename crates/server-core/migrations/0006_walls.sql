-- Who may touch which table, and which rows of it (ADR-0009 §4.1).
--
-- bidcad_app   content, under both walls: between workspaces, and inside a company. No right to write records,
--              versions, files or pens.
-- bidcad_auth  accounts, companies, payments. No content at all.
-- Calls in policies stand in `(select …)`, so that they run once for a query and not once for a row.

-- ---------------------------------------------------------------- row security: every table of a workspace, forced
do $$
declare
  t text;
begin
  foreach t in array array[
    'memberships', 'seats', 'invites', 'subscriptions', 'payment_orders', 'accepted_texts', 'payment_reminders',
    'drawings', 'drawing_leases', 'drawing_ops', 'drawing_history', 'drawing_versions', 'version_files', 'uploads', 'blobs',
    'audit_log',
    -- The workspaces themselves.
    'tenants',
    -- Not of a workspace, but the role for content touches them: there it sees only the account that asks.
    'action_keys', 'new_browser_opens'] loop
    execute format('alter table %I enable row level security', t);
    execute format('alter table %I force row level security', t);
  end loop;
end
$$;

-- ---------------------------------------------------------------- drawings
grant select on drawings, drawing_history, version_files, blobs, drawing_rights to bidcad_app;
-- The number of a drawing is drawn here and never brought along. The bin is bin_drawing().
grant insert (tenant_id, name, holder_id, created_by), update (name) on drawings to bidcad_app;
-- Without `session_id`: the number of a session is nobody else's business.
grant select (tenant_id, drawing_id, seq, step, kind, times, format, before, after, command, label, author, ai, journal, position, body,
              made_at, created_at) on drawing_ops to bidcad_app;
grant select (id, tenant_id, drawing_id, at_seq, at_step, kind, rank, format, blob_id, drawing_digest, checked_at, author, ai, owner_only,
              removed_at, created_at) on drawing_versions to bidcad_app;
-- Without the hashes of pen and ticket. The policy shows uploads of the own session only.
grant select (tenant_id, drawing_id, account_id, tab, state, closes_at, created_at) on drawing_leases to bidcad_app;
grant select (id, tenant_id, drawing_id, account_id, session_id, holder_id, at_seq, named, finish_by, state, late, created_at)
  on uploads to bidcad_app;

create policy look on drawings for select to bidcad_app using (
  tenant_id = (select tenant()) and removed_at is null and (
       (holder_id = (select account()) and (select may('look', 'holder')))
    or (select may('look', 'owner'))));
create policy make on drawings for insert to bidcad_app with check (
  tenant_id = (select tenant()) and holder_id = (select account()) and created_by = (select account())
  and (select may('edit', 'holder')));
create policy change on drawings for update to bidcad_app
  using (
    tenant_id = (select tenant()) and removed_at is null and (
         (holder_id = (select account()) and (select may('edit', 'holder')))
      or (select may('edit', 'owner'))))
  with check (
    tenant_id = (select tenant()) and removed_at is null and (
         (holder_id = (select account()) and (select may('edit', 'holder')))
      or (select may('edit', 'owner'))));

-- What belongs to a drawing inherits its wall: the policy of `drawings` applies inside `exists`. One condition more: the
-- holder sees it from `holder_from_seq` on, the owner of the workspace all of it (§6). The version at that place holds
-- everything up to its record, so records begin after it.
create policy look on drawing_leases for select to bidcad_app using (
  tenant_id = (select tenant())
  and exists (select 1 from drawings d where d.tenant_id = drawing_leases.tenant_id and d.id = drawing_leases.drawing_id));
create policy look on drawing_ops for select to bidcad_app using (
  tenant_id = (select tenant())
  and exists (select 1 from drawings d where d.tenant_id = drawing_ops.tenant_id and d.id = drawing_ops.drawing_id
                and (drawing_ops.seq > d.holder_from_seq or (select may('look', 'owner')))));
create policy look on drawing_history for select to bidcad_app using (
  tenant_id = (select tenant()) and removed_at is null
  and exists (select 1 from drawings d where d.tenant_id = drawing_history.tenant_id and d.id = drawing_history.drawing_id
                and (drawing_history.from_seq > d.holder_from_seq or (select may('look', 'owner')))));
create policy look on drawing_versions for select to bidcad_app using (
  tenant_id = (select tenant()) and removed_at is null
  and exists (select 1 from drawings d where d.tenant_id = drawing_versions.tenant_id and d.id = drawing_versions.drawing_id
                and ((drawing_versions.at_seq >= d.holder_from_seq and not drawing_versions.owner_only)
                     or (select may('look', 'owner')))));
create policy look on version_files for select to bidcad_app using (
  tenant_id = (select tenant())
  and exists (select 1 from drawing_versions v where v.tenant_id = version_files.tenant_id
                and v.drawing_id = version_files.drawing_id and v.id = version_files.version_id));
-- A file is seen through what uses it and by nothing else, so the past is hidden in the files underneath too.
create policy look on blobs for select to bidcad_app using (
  tenant_id = (select tenant()) and removed_at is null
  and (exists (select 1 from drawing_versions v where v.tenant_id = blobs.tenant_id
                 and v.drawing_id = blobs.drawing_id and v.blob_id = blobs.id)
    or exists (select 1 from version_files f where f.tenant_id = blobs.tenant_id
                 and f.drawing_id = blobs.drawing_id and f.blob_id = blobs.id)
    or exists (select 1 from drawing_history h where h.tenant_id = blobs.tenant_id
                 and h.drawing_id = blobs.drawing_id and h.blob_id = blobs.id)));
-- The uploads of this very session, also in the minutes it has left after its end (§2.3).
create policy look on uploads for select to bidcad_app using (
  tenant_id = (select tenant()) and account_id = (select account()) and session_id = (select session()));

-- ---------------------------------------------------------------- the log
-- The owner reads everything of the workspace, an administrator the lines about people, everybody else nothing (§6).
grant select, insert (tenant_id, kind, actor, person, drawing_id, ai, action, outcome, count) on audit_log to bidcad_app;
grant insert (tenant_id, kind, actor, person, drawing_id, ai, action, outcome, count) on audit_log to bidcad_auth;
create policy look on audit_log for select to bidcad_app using (
  tenant_id = (select tenant())
  and ((select my_role()) = 'owner' or ((select my_role()) = 'administrator' and kind = 'people')));
create policy add on audit_log for insert to bidcad_app with check (
  tenant_id = (select tenant()) and actor = (select account()) and kind = 'drawings'
  and exists (select 1 from drawings d where d.tenant_id = audit_log.tenant_id and d.id = audit_log.drawing_id));
create policy add_any on audit_log for insert to bidcad_auth
  with check (tenant_id = (select here()) and kind <> 'support' and actor is not distinct from (select account()));

-- ---------------------------------------------------------------- once, and what a new browser opened
grant select, insert, update (answer) on action_keys to bidcad_app;
grant select, insert, update (answer), delete on action_keys to bidcad_auth;
create policy own on action_keys for all to bidcad_app
  using (actor = (select account())::text) with check (actor = (select account())::text);
-- Without a person (a message of the payment provider, signing up) the actor is a word and never the number of an account.
create policy own_or_none on action_keys for all to bidcad_auth
  using (actor = (select account())::text or ((select nobody()) and actor !~ '^[0-9a-f]{8}-'))
  with check (actor = (select account())::text or ((select nobody()) and actor !~ '^[0-9a-f]{8}-'));
-- The job that clears old keys.
create policy old_look on action_keys for select to bidcad_auth using ((select nobody()) and expires_at < now());
create policy old_remove on action_keys for delete to bidcad_auth using ((select nobody()) and expires_at < now());

grant select, insert (account_id, drawing_id) on new_browser_opens to bidcad_app;
create policy own on new_browser_opens for select to bidcad_app using (account_id = (select account()));
create policy add on new_browser_opens for insert to bidcad_app with check (
  account_id = (select account()) and exists (select 1 from drawings d where d.id = new_browser_opens.drawing_id));

-- ---------------------------------------------------------------- accounts and the connection of an AI
grant select, insert, update, delete
  on accounts, known_browsers, mail_tokens, mail_outbox, guess_counters, login_tickets,
     oauth_clients, oauth_requests, ai_connections, ai_tokens
  to bidcad_auth;
-- The end of a session is not among its rights: that is end_session() and nothing else.
grant select,
  insert (id, account_id, cookie_hash, public_key, binding, chain_hash, networks, browser, system),
  update (binding, chain_hash, recent_proofs, networks, last_seen_at, last_active_at,
          job_number, job_kind, job_began_at, job_done, job_of, ai_page_at)
  on sessions to bidcad_auth;

-- ---------------------------------------------------------------- companies and payments
-- Everything of a workspace asks for here(), money and names for owned() (0005): a workspace that somebody only names
-- shows nothing. What a person of the workspace may do with the rows of others is in the guards of 0007.
grant select, insert (id, kind, name), update (name) on tenants to bidcad_auth;
grant select, insert (tenant_id, account_id, role), update (role, ended_at) on memberships to bidcad_auth;
grant select, insert, update, delete on seats to bidcad_auth;
-- Without the time: whether an invitation is younger than a goodbye decides whether it counts.
grant select, insert (hash, tenant_id, seat_id, mail, role, invited_by, expires_at), update (accepted_at, void_at)
  on invites to bidcad_auth;
grant select, insert, update on subscriptions, payment_orders to bidcad_auth;
grant select on drawing_rights to bidcad_auth;

-- Whoever founds a workspace draws its number, sets it for the transaction, and does not belong to it yet.
create policy look on tenants for select to bidcad_auth using (
  id = (select here())
  or exists (select 1 from memberships m where m.tenant_id = tenants.id and m.account_id = (select account()) and m.ended_at is null));
create policy make on tenants for insert to bidcad_auth with check (id = (select tenant()) and (select account()) is not null);
create policy change on tenants for update to bidcad_auth using (id = (select owned())) with check (id = (select owned()));

-- Rows of the workspace or of the person may be read, only rows of the workspace changed.
create policy look on memberships for select to bidcad_auth
  using (tenant_id = (select here()) or account_id = (select account()));
-- Joining and founding: the guard asks for an invitation, or for an empty workspace.
create policy make on memberships for insert to bidcad_auth with check (tenant_id = (select tenant()));
create policy change on memberships for update to bidcad_auth
  using (tenant_id = (select here())) with check (tenant_id = (select tenant()));

create policy look on seats for select to bidcad_auth
  using (tenant_id = (select here()) or account_id = (select account()));
create policy make on seats for insert to bidcad_auth with check (tenant_id = (select here()));
create policy change on seats for update to bidcad_auth
  using (tenant_id = (select here())) with check (tenant_id = (select here()));
create policy remove on seats for delete to bidcad_auth using (tenant_id = (select here()));

-- An invitation belongs to the address it was written to.
create policy look on invites for select to bidcad_auth using (
  tenant_id = (select here())
  or lower(mail) = (select lower(a.mail) from accounts a where a.id = (select account()) and a.mail_confirmed_at is not null));
create policy make on invites for insert to bidcad_auth with check (tenant_id = (select here()));
create policy change on invites for update to bidcad_auth
  using (tenant_id = (select here())) with check (tenant_id = (select here()));

create policy look on subscriptions for select to bidcad_auth using (
  tenant_id = (select here())
  or exists (select 1 from memberships m where m.tenant_id = subscriptions.tenant_id
               and m.account_id = (select account()) and m.ended_at is null));
create policy make on subscriptions for insert to bidcad_auth with check (tenant_id = (select owned()));
create policy change on subscriptions for update to bidcad_auth
  using (tenant_id = (select owned())) with check (tenant_id = (select owned()));

create policy look on payment_orders for select to bidcad_auth using (tenant_id = (select owned()));
create policy make on payment_orders for insert to bidcad_auth with check (tenant_id = (select owned()));
create policy change on payment_orders for update to bidcad_auth
  using (tenant_id = (select owned())) with check (tenant_id = (select owned()));

-- What was agreed to: written in the name of the person who asks, never changed, never removed. The time is ours.
grant select, insert (account_id, tenant_id, order_id, text, version, locale) on accepted_texts to bidcad_auth;
create policy look on accepted_texts for select to bidcad_auth
  using (tenant_id = (select owned()) or account_id = (select account()));
create policy make on accepted_texts for insert to bidcad_auth
  with check (account_id = (select account()) and (tenant_id is null or tenant_id = (select here())));

-- A reminder that went out is a proof: from then on nobody changes it.
grant select, insert (tenant_id, period_end, kind, days_before, account_id, mail_id), update (mail_id, sent_at)
  on payment_reminders to bidcad_auth;
create policy look on payment_reminders for select to bidcad_auth using (tenant_id = (select owned()));
create policy make on payment_reminders for insert to bidcad_auth with check (tenant_id = (select owned()));
create policy change on payment_reminders for update to bidcad_auth
  using (tenant_id = (select owned()) and sent_at is null) with check (tenant_id = (select owned()));

-- ---------------------------------------------------------------- the copy before a change of the structure
grant select on all tables in schema bidcad to bidcad_backup;
alter default privileges in schema bidcad grant select on tables to bidcad_backup;
