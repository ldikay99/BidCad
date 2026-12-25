-- The people and drawings all tests start from. Invented. Every id is made from a word: test.id('mia').
create schema test;
create function test.id(word text) returns uuid language sql immutable as $$ select md5(word)::uuid $$;
create function test.hash(word text) returns bytea language sql immutable as $$ select sha256(convert_to(word, 'UTF8')) $$;

-- What an id stands for, so that a test can say which one it saw.
create table test.names (id uuid primary key, word text not null);

create function test.person(word text) returns void language sql as $$
  insert into bidcad.accounts (id, mail, mail_confirmed_at, password_hash, name, country, state, vault_salt)
    values (test.id(word), word || '@example.test', now(), '$argon2id$none', word, 'US', 'NY', test.hash(word));
  insert into test.names values (test.id(word), word);
  insert into bidcad.sessions (id, account_id, cookie_hash, public_key, chain_hash, browser, system)
    values (test.id('session ' || word), test.id(word), test.hash('cookie ' || word), test.hash('key ' || word),
            test.hash('chain ' || word), 'Firefox', 'Windows');
$$;
create function test.workspace(word text, kind text, status text) returns void language sql as $$
  insert into bidcad.tenants (id, kind, name) values (test.id(word), kind, word);
  insert into bidcad.subscriptions (tenant_id, status) values (test.id(word), status);
$$;
create function test.member(tenant text, word text, role text, seat boolean) returns void language sql as $$
  insert into bidcad.memberships (tenant_id, account_id, role) values (test.id(tenant), test.id(word), role);
  insert into bidcad.seats (id, tenant_id, account_id) select test.id('seat ' || tenant || ' ' || word), test.id(tenant), test.id(word) where seat;
$$;

-- A drawing with something in every table: five records (the first two also packed), versions at the start, at 3 and at
-- 5, files, an upload. Whoever holds it sees it from `from_seq` on.
create function test.drawing(tenant text, word text, holder text, maker text, from_seq bigint) returns void
  language plpgsql set search_path = bidcad, pg_temp
as $$
declare
  t constant uuid := test.id(tenant);
  d constant uuid := test.id(word);
  made_by constant uuid := test.id(maker);
  f text;
begin
  insert into drawings (id, tenant_id, name, holder_id, created_by, head_seq, head_step, head_digest)
    values (d, t, word, test.id(holder), made_by, 5, 5, '\x0000000000000005');
  insert into test.names values (d, word);
  foreach f in array array['start', 'three', 'five', 'late', 'picture', 'old picture', 'block'] loop
    insert into blobs (id, tenant_id, drawing_id, sha256, size, key)
      values (test.id(word || ' ' || f), t, d, test.hash(word || f), 10, 't/' || t || '/' || test.id(word || f));
    insert into test.names values (test.id(word || ' ' || f), word || ' ' || f);
  end loop;
  insert into drawing_ops (tenant_id, drawing_id, seq, step, format, before, after, command, label, author, journal, position, body, made_at)
    select t, d, n, n, 1, decode(lpad(to_hex(n - 1), 16, '0'), 'hex'), decode(lpad(to_hex(n), 16, '0'), 'hex'),
           'line', 'Line', made_by, test.id(word || ' journal'), n, '\x7b7d', now()
      from generate_series(1, 5) n;
  insert into drawing_history (tenant_id, drawing_id, from_seq, to_seq, from_step, to_step, blob_id)
    values (t, d, 1, 2, 1, 2, test.id(word || ' block'));
  insert into drawing_versions (id, tenant_id, drawing_id, at_seq, at_step, kind, rank, format, blob_id, drawing_digest, author, owner_only)
    values (test.id(word || ' v start'), t, d, 0, 0, 'start', 'whole', 1, test.id(word || ' start'), '\x0000000000000000', made_by, false),
           (test.id(word || ' v three'), t, d, 3, 3, 'hand_over', 'whole', 1, test.id(word || ' three'), '\x0000000000000003', made_by, false),
           (test.id(word || ' v five'), t, d, 5, 5, 'between', 'other', 1, test.id(word || ' five'), '\x0000000000000005', made_by, false),
           -- Came in after the drawing had been passed on: for the owner alone when it was.
           (test.id(word || ' v late'), t, d, 5, 5, 'separate', 'whole', 1, test.id(word || ' late'), '\x0000000000000009', made_by, from_seq > 0);
  insert into version_files (tenant_id, drawing_id, version_id, path, blob_id)
    values (t, d, test.id(word || ' v start'), 'plan.png', test.id(word || ' old picture')),
           (t, d, test.id(word || ' v five'), 'plan.png', test.id(word || ' picture'));
  insert into audit_log (tenant_id, kind, actor, drawing_id, action, outcome) values (t, 'drawings', made_by, d, 'drawing.made', 'done');
  update drawings set holder_from_seq = from_seq where id = d;
end
$$;
create function test.pen(tenant text, word text, who text) returns void language sql as $$
  insert into bidcad.drawing_leases (tenant_id, drawing_id, account_id, session_id, tab, pen_hash)
    values (test.id(tenant), test.id(word), test.id(who), test.id('session ' || who), 'tab', test.hash('pen ' || word));
  insert into bidcad.uploads (id, tenant_id, drawing_id, account_id, session_id, holder_id, at_seq, named, ticket_hash, finish_by)
    values (test.id('upload ' || word), test.id(tenant), test.id(word), test.id(who), test.id('session ' || who), test.id(who), 5, '{}',
            test.hash('ticket ' || word), now() + interval '1 hour');
$$;

select test.person(w) from unnest(array['olga', 'adam', 'mia', 'carl', 'nina', 'fred', 'rita', 'ron', 'paul', 'lena', 'luis', 'gina', 'pia']) w;

-- A company whose owner has no seat. Nina was invited and has none either. Fred has left.
select test.workspace('studio', 'company', 'active');
select test.member('studio', 'olga', 'owner', false), test.member('studio', 'adam', 'administrator', true),
       test.member('studio', 'mia', 'member', true), test.member('studio', 'carl', 'member', true),
       test.member('studio', 'nina', 'member', false), test.member('studio', 'fred', 'member', false);
update bidcad.memberships set ended_at = now() where account_id = test.id('fred');
-- Another company, whose owner has a seat.
select test.workspace('rival', 'company', 'active');
select test.member('rival', 'rita', 'owner', true), test.member('rival', 'ron', 'member', true);
-- Two single persons. Mia is in the company too.
select test.workspace('paul home', 'person', 'active'), test.member('paul home', 'paul', 'owner', true);
select test.workspace('mia home', 'person', 'active'), test.member('mia home', 'mia', 'owner', true);
-- A company that stopped paying, one whose payment just failed, one that never paid.
select test.workspace('lapsed', 'company', 'read_only');
select test.member('lapsed', 'lena', 'owner', false), test.member('lapsed', 'luis', 'member', true);
select test.workspace('gina home', 'person', 'payment_failed'), test.member('gina home', 'gina', 'owner', true);
select test.workspace('pia home', 'person', 'pending'), test.member('pia home', 'pia', 'owner', true);

select test.drawing('studio', 'plan adam', 'adam', 'adam', 0), test.drawing('studio', 'plan mia', 'mia', 'mia', 0),
       test.drawing('studio', 'plan carl', 'carl', 'carl', 0),
       test.drawing('studio', 'plan waiting', null, 'fred', 3), test.drawing('studio', 'plan passed', 'mia', 'fred', 3),
       test.drawing('rival', 'plan rita', 'rita', 'rita', 0), test.drawing('rival', 'plan ron', 'ron', 'ron', 0),
       test.drawing('paul home', 'plan paul', 'paul', 'paul', 0), test.drawing('mia home', 'plan home', 'mia', 'mia', 0),
       test.drawing('lapsed', 'plan luis', 'luis', 'luis', 0), test.drawing('gina home', 'plan gina', 'gina', 'gina', 0),
       test.drawing('pia home', 'plan pia', 'pia', 'pia', 0);
select test.pen('studio', 'plan mia', 'mia'), test.pen('studio', 'plan carl', 'carl'), test.pen('rival', 'plan ron', 'ron'),
       test.pen('paul home', 'plan paul', 'paul');
insert into bidcad.audit_log (tenant_id, kind, actor, person, action, outcome)
  values (test.id('studio'), 'people', test.id('olga'), test.id('nina'), 'people.invite', 'done');
insert into bidcad.audit_log (tenant_id, kind, drawing_id, action, outcome, reason)
  values (test.id('studio'), 'support', test.id('plan mia'), 'drawing.opened_by_us', 'done', 'Olga asked: it does not open');
insert into bidcad.invites (hash, tenant_id, mail, role, invited_by, expires_at)
  values (test.hash('invite'), test.id('studio'), 'Paul@Example.test', 'member', test.id('olga'), now() + interval '7 days');
insert into bidcad.payment_orders (id, tenant_id, purpose, price_id, seats, net_cents, currency, period_start, period_end, payable_until)
  select test.id('order ' || w), test.id(w), 'first', '2026-month', 1, 24900, 'USD', now(), now() + interval '1 month', now() + interval '1 hour'
    from unnest(array['studio', 'rival', 'paul home']) w;
insert into bidcad.accepted_texts (account_id, text, version, locale)
  select id, 'terms', '2026-12', 'en' from bidcad.accounts;
insert into bidcad.accepted_texts (account_id, tenant_id, order_id, text, version, locale)
  values (test.id('olga'), test.id('studio'), test.id('order studio'), 'renewal', '2026-12', 'en'),
         (test.id('rita'), test.id('rival'), test.id('order rival'), 'renewal', '2026-12', 'en');
insert into bidcad.payment_reminders (tenant_id, period_end, kind, days_before, account_id, sent_at)
  values (test.id('studio'), now(), 'renewal', 35, test.id('olga'), now()), (test.id('rival'), now(), 'renewal', 35, test.id('rita'), now());
insert into bidcad.oauth_clients (id, name, redirect_uris) values ('https://ai.example.test/client', 'An AI', '{https://ai.example.test/back}');
insert into bidcad.ai_connections (id, account_id, client_id, active_session)
  values (test.id('ai mia'), test.id('mia'), 'https://ai.example.test/client', test.id('session mia'));
insert into bidcad.oauth_requests (id, client_id, redirect_uri, challenge, resource, expires_at, account_id, session_id, epoch, code_hash)
  values (test.id('sign-in mia'), 'https://ai.example.test/client', 'https://ai.example.test/back', repeat('c', 43),
          'https://bidcad.example.test/mcp', now() + interval '1 minute', test.id('mia'), test.id('session mia'), 0, test.hash('code'));

grant usage on schema test to bidcad_app, bidcad_auth;
grant select on test.names to bidcad_app, bidcad_auth;
