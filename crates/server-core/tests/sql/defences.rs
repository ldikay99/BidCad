//! Every defence taken out once: the check that watches it has to fail (ADR-0009 §9.4, point 1).

use crate::world::*;
use crate::{catalogue, deadlocks, money, pens, people, sessions, walls};

/// What is taken out, and how.
enum Without {
    /// These statements.
    Sql(&'static str),
    /// This piece of a function (as PostgreSQL prints it), replaced by another.
    InFunction(&'static str, &'static str, &'static str),
    /// This piece of the condition of a policy: table, policy, piece, replacement.
    InPolicy(&'static str, &'static str, &'static str, &'static str),
    /// All of these, where a second defence stands behind the first.
    All(&'static [Without]),
}
use Without::*;

/// What is taken out, how, which check has to notice it, and what that check has to say: noticing something else is no proof.
fn defences() -> Vec<(&'static str, Without, Check, &'static [&'static str])> {
    vec![
        (
            "the policy of drawings",
            Sql("drop policy look on bidcad.drawings; create policy look on bidcad.drawings for select to bidcad_app using (true)"),
            check!(walls::wall_inside_company),
            &["olga in studio, drawings", "got [\"plan adam\", \"plan carl\", \"plan gina\", \"plan home\""],
        ),
        (
            "row security of drawings",
            Sql("alter table bidcad.drawings disable row level security"),
            check!(walls::wall_inside_company),
            &["olga in studio, drawings", "got [\"plan adam\", \"plan carl\", \"plan gina\", \"plan home\""],
        ),
        (
            "row security of records",
            Sql("alter table bidcad.drawing_ops disable row level security"),
            check!(walls::wall_inside_company),
            &["olga in studio, drawing_ops", "got [\"plan adam\", \"plan carl\", \"plan gina\", \"plan home\""],
        ),
        (
            "row security of versions",
            Sql("alter table bidcad.drawing_versions disable row level security"),
            check!(walls::wall_inside_company),
            &["olga in studio, drawing_versions", "got [\"plan adam\", \"plan carl\", \"plan gina\", \"plan home\""],
        ),
        (
            "row security of files",
            Sql("alter table bidcad.blobs disable row level security"),
            check!(walls::wall_inside_company),
            &["olga in studio, blobs", "got [\"plan adam\", \"plan carl\", \"plan gina\", \"plan home\""],
        ),
        (
            "row security of files of versions",
            Sql("alter table bidcad.version_files disable row level security"),
            check!(walls::wall_inside_company),
            &["olga in studio, version_files", "got [\"plan adam\", \"plan carl\", \"plan gina\", \"plan home\""],
        ),
        (
            "row security of pens",
            Sql("alter table bidcad.drawing_leases disable row level security"),
            check!(walls::wall_inside_company),
            &["olga in studio sees plan paul in drawing_leases"],
        ),
        (
            "row security of blocks",
            Sql("alter table bidcad.drawing_history disable row level security"),
            check!(walls::wall_inside_company),
            &["olga in studio sees plan gina in drawing_history"],
        ),
        (
            "the wall between workspaces",
            InPolicy("drawings", "look", "tenant_id = ( SELECT bidcad.tenant() AS tenant)", "true"),
            check!(walls::the_wall_between_workspaces_holds_alone),
            &["mia in studio", "got [\"plan home\", \"plan mia\", \"plan passed\"]"],
        ),
        (
            "the wall inside the company",
            InPolicy("drawings", "look", "holder_id = ( SELECT bidcad.account() AS account)", "true"),
            check!(walls::wall_inside_company),
            &["adam in studio, drawings", "got [\"plan adam\", \"plan carl\", \"plan mia\", \"plan passed\""],
        ),
        (
            "the wall for changes",
            InPolicy("drawings", "change", "holder_id = ( SELECT bidcad.account() AS account)", "true"),
            check!(walls::only_who_may_edit_changes_a_drawing),
            &["mia renames everything", "got 5"],
        ),
        (
            "the right to edit",
            Sql("insert into bidcad.drawing_rights (status, relation, seat, action) values ('read_only', 'holder', true, 'edit')"),
            check!(walls::only_who_may_edit_changes_a_drawing),
            &["luis renames plan luis", "got 1"],
        ),
        (
            "the maker of a drawing",
            Sql(
                "drop policy make on bidcad.drawings; create policy make on bidcad.drawings for insert to bidcad_app with check (tenant_id = (select bidcad.tenant()) and (select bidcad.may('edit', 'holder')))",
            ),
            check!(walls::only_who_may_edit_changes_a_drawing),
            &["a drawing in studio for carl by mia", "got None"],
        ),
        (
            "the seat",
            InFunction("may(text, text)", "r.seat = exists", "r.seat >= exists"),
            check!(catalogue::the_five_lines_are_equal_in_file_and_database),
            &["olga, Active, seat false, as Holder: Look", "got [\"true\"]"],
        ),
        (
            "the role",
            InFunction("may(text, text)", "m.role = 'owner'", "true"),
            check!(walls::wall_inside_company),
            &["adam in studio, drawings", "got [\"plan adam\", \"plan carl\", \"plan mia\", \"plan passed\""],
        ),
        (
            "the end of the membership",
            InFunction("may(text, text)", "m.ended_at is null", "true"),
            check!(walls::who_left_reads_nothing),
            &["adam, drawings", "got 1"],
        ),
        (
            "the end of the membership, log",
            InFunction("my_role()", "m.ended_at is null", "true"),
            check!(walls::who_left_reads_nothing),
            &["adam, log", "got 1"],
        ),
        (
            "the workspace of the seat",
            InFunction("may(text, text)", "p.tenant_id = m.tenant_id", "true"),
            check!(walls::who_left_reads_nothing),
            &["a seat at home only, in the company", "got 2"],
        ),
        (
            "the payment",
            InFunction("may(text, text)", "r.status = s.status", "true"),
            check!(walls::wall_inside_company),
            &["pia in pia home, drawings", "got [\"plan pia\"]"],
        ),
        (
            "the live session",
            InFunction("may(text, text)", "and l.ended_at is null", ""),
            check!(walls::a_closed_place_reads_nothing),
            &["after", "got 2"],
        ),
        (
            "whose session it is",
            InFunction("may(text, text)", "and l.account_id = m.account_id", ""),
            check!(walls::a_missing_setting_shows_nothing),
            &["Asks { tenant: \"studio\", account: \"olga\", session: \"mia\" } i", "got 35"],
        ),
        (
            "nothing without a workspace",
            Sql(
                "drop policy look on bidcad.drawings; create policy look on bidcad.drawings for select to bidcad_app using ((select bidcad.tenant()) is null or tenant_id = (select bidcad.tenant()))",
            ),
            check!(walls::a_missing_setting_shows_nothing),
            &["Asks { tenant: \"\", account: \"\", session: \"\" } in drawings", "got 12"],
        ),
        (
            "nothing without an account",
            Sql(
                "drop policy look on bidcad.seats; create policy look on bidcad.seats for select to bidcad_auth using (tenant_id = coalesce((select bidcad.here()), tenant_id))",
            ),
            check!(walls::a_missing_setting_shows_nothing),
            &["accounts, nothing set, seats", "got 10"],
        ),
        (
            "the past of a drawing, records",
            InPolicy("drawing_ops", "look", "seq > d.holder_from_seq", "seq > 0"),
            check!(walls::receiver_sees_no_past),
            &["records of the receiver", "got [\"1\", \"2\", \"3\", \"4\", \"5\"]"],
        ),
        (
            "the past of a drawing, versions",
            InPolicy("drawing_versions", "look", "at_seq >= d.holder_from_seq", "at_seq >= 0"),
            check!(walls::receiver_sees_no_past),
            &["versions of the receiver", "got [\"0 start\", \"3 hand_over\", \"5 between\"]"],
        ),
        (
            "the past of a drawing, late work",
            InPolicy("drawing_versions", "look", "NOT drawing_versions.owner_only", "true"),
            check!(walls::receiver_sees_no_past),
            &["versions of the receiver", "got [\"3 hand_over\", \"5 between\", \"5 separate\"]"],
        ),
        (
            "the past of a drawing, blocks",
            InPolicy("drawing_history", "look", "from_seq > d.holder_from_seq", "from_seq > 0"),
            check!(walls::receiver_sees_no_past),
            &["files of the receiver", "got [\"plan passed block\", \"plan passed five\""],
        ),
        (
            "the rights of the role for content",
            Sql("grant insert on bidcad.drawing_ops to bidcad_app"),
            check!(catalogue::content_is_written_by_functions_only),
            &["the role for content may write it: [\"drawing_ops INSERT\"]"],
        ),
        (
            "the hash of the pen",
            Sql("grant select on bidcad.drawing_leases to bidcad_app"),
            check!(walls::the_roles_have_no_other_way),
            &["select session_id from bidcad.drawing_leases", "got None"],
        ),
        (
            "ending a session by hand",
            Sql("grant update (ended_at, end_reason) on bidcad.sessions to bidcad_auth"),
            check!(walls::the_roles_have_no_other_way),
            &["update bidcad.sessions set ended_at = now(), end_reason = 'b", "got None"],
        ),
        (
            "the owner of the functions",
            Sql("alter function bidcad.close_pens(uuid, uuid, uuid, interval) owner to bidcad_owner"),
            check!(catalogue::functions_are_closed_by_default),
            &["with the rights of the wrong role: [\"close_pens\"]"],
        ),
        (
            "the wall between companies",
            Sql("alter table bidcad.memberships disable row level security"),
            check!(walls::companies_are_apart_too),
            &["from another company", "got 6"],
        ),
        (
            "changing only inside the workspace",
            Sql("alter policy change on bidcad.subscriptions using (true) with check (true)"),
            check!(walls::companies_are_apart_too),
            &["ron: update bidcad.subscriptions set status = 'read_only'", "got 7"],
        ),
        (
            "the address of an invitation",
            Sql("drop policy look on bidcad.invites; create policy look on bidcad.invites for select to bidcad_auth using (accepted_at is null)"),
            check!(walls::companies_are_apart_too),
            &["somebody else", "got 1"],
        ),
        (
            "what an administrator reads",
            InPolicy("audit_log", "look", "kind = 'people'", "kind <> 'none'"),
            check!(walls::the_log_tells_each_what_is_theirs),
            &["adam in studio", "got 7"],
        ),
        (
            "a drawing in a line about people",
            Sql("alter table bidcad.audit_log drop constraint only_drawings_name_a_drawing"),
            check!(walls::the_log_tells_each_what_is_theirs),
            &["a drawing in a line about people", "got None"],
        ),
        (
            "what we did, only by us",
            InPolicy("audit_log", "add_any", "(kind <> 'support'::text)", "true"),
            check!(walls::the_log_tells_each_what_is_theirs),
            &["the server writes support", "got Some(\"23514\")"],
        ),
        (
            "why we did it",
            Sql("alter table bidcad.audit_log drop constraint support_says_what_and_why"),
            check!(walls::the_log_tells_each_what_is_theirs),
            &["support without a reason", "got None"],
        ),
        (
            "proofs that stay",
            Sql(
                "grant delete on bidcad.accepted_texts to bidcad_auth; create policy gone on bidcad.accepted_texts for delete to bidcad_auth using (tenant_id = (select bidcad.tenant()))",
            ),
            check!(walls::proofs_stay),
            &["delete from bidcad.accepted_texts", "got None"],
        ),
        ("proofs of others", Sql("alter table bidcad.accepted_texts disable row level security"), check!(walls::proofs_stay), &["mia in ", "got 15"]),
        (
            "not more back than paid",
            Sql("alter table bidcad.payment_orders drop constraint not_more_back_than_paid"),
            check!(money::the_sums_of_an_order_fit),
            &["update bidcad.payment_orders set given_back_cents = 100", "got None"],
        ),
        (
            "keys of others",
            Sql("alter table bidcad.action_keys disable row level security"),
            check!(walls::keys_and_openings_are_ones_own),
            &["read", "got 2"],
        ),
        (
            "openings of others",
            Sql("alter table bidcad.new_browser_opens disable row level security"),
            check!(walls::keys_and_openings_are_ones_own),
            &["insert into bidcad.new_browser_opens (account_id, drawing_id", "got None"],
        ),
        (
            "forcing row security",
            Sql("alter table bidcad.seats no force row level security"),
            check!(catalogue::every_table_of_a_workspace_has_its_wall),
            &["row security is not on and forced: [\"seats\"]"],
        ),
        (
            "a policy for each right",
            Sql("grant delete on bidcad.invites to bidcad_auth"),
            check!(catalogue::every_table_of_a_workspace_has_its_wall),
            &["a role may touch it and no policy says which rows: [\"invites bidcad_auth DELETE\"]"],
        ),
        (
            "the workspace in every key",
            Sql("alter table bidcad.seats add foreign key (order_id) references bidcad.payment_orders (id)"),
            check!(catalogue::keys_contain_the_workspace),
            &["a key without the workspace: [\"seats_order_id_fkey\"]"],
        ),
        (
            "an index for every key",
            Sql("drop index bidcad.drawings_holder"),
            check!(catalogue::keys_contain_the_workspace),
            &["a key without an index: [\"bidcad.drawings drawings_holder_id_fkey\"]"],
        ),
        (
            "the fixed search_path",
            Sql("alter function bidcad.may(text, text) reset search_path"),
            check!(catalogue::functions_are_closed_by_default),
            &["no fixed search_path: [\"may\"]"],
        ),
        (
            "closed functions",
            Sql("grant execute on function bidcad.end_session(uuid, text) to public"),
            check!(catalogue::functions_are_closed_by_default),
            &["everybody may call it: [\"end_session\"]"],
        ),
        (
            "closed functions of tomorrow",
            Sql("alter default privileges for role bidcad_owner grant execute on functions to public"),
            check!(catalogue::functions_are_closed_by_default),
            &["a new function is open to everybody: [\"tomorrow\"]"],
        ),
        (
            "the file and the table",
            Sql("delete from bidcad.drawing_rights where status = 'disputed' and action = 'download' and relation = 'holder'"),
            check!(catalogue::the_five_lines_are_equal_in_file_and_database),
            &["[\"disputed holder true download: only in the file\"]"],
        ),
        (
            "one live session",
            Sql("drop index bidcad.one_live_session"),
            check!(sessions::two_live_sessions_are_impossible),
            &["it did not wait for the other transaction"],
        ),
        (
            "one last upload",
            Sql("drop index bidcad.one_last_upload"),
            check!(sessions::one_last_upload_and_not_two),
            &["two uploads finished after the end"],
        ),
        (
            "the end of the AI",
            InFunction("end_session(uuid, text)", "update ai_connections set active_session = null where active_session = of_session;", ""),
            check!(sessions::an_end_takes_everything_pending),
            &["taken_over: active AI", "got 1"],
        ),
        (
            "the end of a sign-in",
            InFunction("end_session(uuid, text)", "session_id = of_session and used_at is null", "false"),
            check!(sessions::an_end_takes_everything_pending),
            &["taken_over: sign-in of an AI", "got 1"],
        ),
        (
            "the end of the pen",
            InFunction("end_session(uuid, text)", "perform close_pens", "-- "),
            check!(sessions::an_end_takes_everything_pending),
            &["taken_over: pen Some(999999) s"],
        ),
        (
            "the end of uploads",
            InFunction("end_session(uuid, text)", "session_id = of_session and state = 'open'", "false"),
            check!(sessions::an_end_takes_everything_pending),
            &["taken_over: pen", "upload Some(3"],
        ),
        (
            "no seconds for a thief",
            InFunction("end_session(uuid, text)", "'not_me', ", ""),
            check!(sessions::an_end_for_safety_leaves_no_seconds),
            &["not_me: time left", "got (Some("],
        ),
        (
            "safety after another end",
            InFunction("end_session(uuid, text)", "if not ended and not coalesce(safety, false) then", "if not ended then"),
            check!(sessions::an_end_for_safety_leaves_no_seconds),
            &["time left", "got (Some("],
        ),
        (
            "one end",
            InFunction("end_session(uuid, text)", "where id = of_session and ended_at is null", "where id = of_session"),
            check!(sessions::a_session_ends_once),
            &["again", "got true"],
        ),
        (
            "one pen",
            Sql("drop index bidcad.one_pen_per_session"),
            check!(pens::one_pen_for_one_session),
            &["it did not wait for the other transaction"],
        ),
        (
            "a lost seat closes the pen",
            Sql("drop trigger seat_closes_pen on bidcad.seats"),
            check!(pens::losing_the_right_closes_the_pen),
            &["update bidcad.seats set account_id = null where account_id =", "got \"plan carl, plan mia, plan paul, plan ron\""],
        ),
        (
            "a lost membership closes the pen",
            Sql("drop trigger membership_closes_pen on bidcad.memberships"),
            check!(pens::losing_the_right_closes_the_pen),
            &["update bidcad.memberships set role = 'administrator' where a", "got \"plan carl, plan mia, plan paul, plan ron\""],
        ),
        (
            "a failed payment closes the pen",
            Sql("drop trigger payment_closes_pen on bidcad.subscriptions"),
            check!(pens::losing_the_right_closes_the_pen),
            &["update bidcad.subscriptions set status = 'read_only'", "got \"plan carl, plan mia, plan paul, plan ron\""],
        ),
        (
            "another holder closes the pen",
            Sql("drop trigger drawing_closes_pen on bidcad.drawings"),
            check!(pens::losing_the_right_closes_the_pen),
            &["another holder", "got \"plan carl, plan mia, plan paul, plan ron\""],
        ),
        (
            "no more time for a closing pen",
            InFunction("close_pens(uuid, uuid, uuid, interval)", "least(closes_at, clock_timestamp() + grace)", "clock_timestamp() + grace"),
            check!(pens::losing_the_right_closes_the_pen),
            &["again", "got \"plan carl, plan mia 5, plan paul, plan ron\""],
        ),
        (
            "the pen and the seat at once",
            Sql("drop trigger seat_closes_pen on bidcad.seats"),
            check!(pens::a_pen_never_outlives_its_right),
            &["pen first, then select bidcad.lock_people", "update bidcad.seats set account_id = null", "got \"open\""],
        ),
        (
            "the pen and the end at once",
            InFunction("end_session(uuid, text)", "perform close_pens", "-- "),
            check!(pens::a_pen_never_outlives_its_right),
            &["pen first, then select ended::text from bidcad.end_session(t", "got \"open\""],
        ),
        (
            "the pen and the payment at once",
            Sql("drop trigger payment_closes_pen on bidcad.subscriptions"),
            check!(pens::a_pen_never_outlives_its_right),
            &["pen first, then update bidcad.subscriptions set status = 're", "got \"open\""],
        ),
        (
            "the pen and the holder at once",
            Sql("drop trigger drawing_closes_pen on bidcad.drawings"),
            check!(pens::a_pen_never_outlives_its_right),
            &["pen first, then another holder", "got \"open\""],
        ),
        (
            "a record and the end at once",
            InFunction("end_session(uuid, text)", "perform close_pens", "-- "),
            check!(pens::a_record_and_the_end_at_once),
            &["it did not wait for the other transaction"],
        ),
        (
            "row security of uploads",
            Sql("alter table bidcad.uploads disable row level security"),
            check!(walls::a_missing_setting_shows_nothing),
            &["Asks { tenant: \"\", account: \"\", session: \"\" } in uploads", "got 4"],
        ),
        (
            "row security of orders",
            Sql("alter table bidcad.payment_orders disable row level security"),
            check!(walls::companies_are_apart_too),
            &["rita, payment_orders", "got 3"],
        ),
        (
            "row security of subscriptions",
            Sql("alter table bidcad.subscriptions disable row level security"),
            check!(walls::companies_are_apart_too),
            &["mia, subscriptions", "got 7"],
        ),
        (
            "row security of reminders",
            Sql("alter table bidcad.payment_reminders disable row level security"),
            check!(walls::companies_are_apart_too),
            &["ron names studio, payment_reminders", "got 1"],
        ),
        (
            "row security of workspaces",
            Sql("alter table bidcad.tenants disable row level security"),
            check!(walls::companies_are_apart_too),
            &["one's own workspaces", "got [\"gina home\", \"lapsed\", \"mia home\", \"paul home\""],
        ),
        (
            "row security of workspaces, named",
            Sql("alter table bidcad.tenants no force row level security"),
            check!(catalogue::every_table_of_a_workspace_has_its_wall),
            &["tables without row security", "got [\"_sqlx_migrations\", \"accounts\", \"ai_connections\""],
        ),
        (
            "belonging, for reading",
            InFunction("here()", "account_id = account()", "true"),
            check!(walls::companies_are_apart_too),
            &["who left", "got 1"],
        ),
        ("belonging, still", InFunction("here()", "and ended_at is null", ""), check!(walls::companies_are_apart_too), &["who left", "got 1"]),
        (
            "owning, for money",
            InFunction("owned()", "and role = 'owner'", ""),
            check!(walls::companies_are_apart_too),
            &["mia: update bidcad.tenants set name = 'mine'", "got 1"],
        ),
        (
            "who acted",
            InPolicy("audit_log", "add_any", "(NOT (actor IS DISTINCT FROM ( SELECT bidcad.account() AS account)))", "true"),
            check!(walls::the_log_tells_each_what_is_theirs),
            &["olga as test.id('mia')", "got None"],
        ),
        (
            "keys without a person",
            InPolicy("action_keys", "own_or_none", "(actor !~ '^[0-9a-f]{8}-'::text)", "true"),
            check!(walls::keys_and_openings_are_ones_own),
            &["without a person: the provider's alone", "got 3"],
        ),
        (
            "the time of a consent",
            Sql("grant insert (accepted_at) on bidcad.accepted_texts to bidcad_auth"),
            check!(walls::proofs_stay),
            &["insert into bidcad.accepted_texts (account_id, text, version", "got None"],
        ),
        (
            "the time of a reminder",
            Sql("grant insert (sent_at) on bidcad.payment_reminders to bidcad_auth"),
            check!(walls::proofs_stay),
            &["insert into bidcad.payment_reminders (tenant_id, period_end,", "got None"],
        ),
        (
            "a reminder that went out",
            InPolicy("payment_reminders", "change", "sent_at IS NULL", "true"),
            check!(walls::proofs_stay),
            &["sent", "got 2"],
        ),
        (
            "an account that agreed",
            Sql("alter table bidcad.accepted_texts drop constraint accepted_texts_account_id_fkey"),
            check!(walls::proofs_stay),
            &["deleting an account that agreed to something", "got None"],
        ),
        (
            "the number of a drawing",
            Sql("grant insert (id) on bidcad.drawings to bidcad_app"),
            check!(walls::the_roles_have_no_other_way),
            &["insert into bidcad.drawings (id, tenant_id, name, holder_id,", "got None"],
        ),
        (
            "the number of a session",
            Sql("grant select (session_id) on bidcad.drawing_ops to bidcad_app"),
            check!(walls::the_roles_have_no_other_way),
            &["select session_id from bidcad.drawing_ops", "got None"],
        ),
        (
            "the column of the bin",
            Sql("grant update (deleted_at) on bidcad.drawings to bidcad_app"),
            check!(walls::the_roles_have_no_other_way),
            &["update bidcad.drawings set deleted_at = now()", "got None"],
        ),
        (
            "the guard of memberships",
            Sql("drop trigger guard on bidcad.memberships"),
            check!(people::only_the_right_people_change_people),
            &["mia: update bidcad.memberships set role = 'administrator'", "got None"],
        ),
        (
            "the guard of memberships, joining",
            Sql("drop trigger guard on bidcad.memberships"),
            check!(people::joining_needs_an_invitation),
            &["withdrawn", "got None"],
        ),
        (
            "the guard of memberships, founding",
            Sql("drop trigger guard on bidcad.memberships"),
            check!(people::an_empty_workspace_gets_one_owner),
            &["a workspace that had one", "got None"],
        ),
        (
            "the guard of seats",
            Sql("drop trigger guard on bidcad.seats"),
            check!(people::only_the_right_people_change_people),
            &["mia: update bidcad.seats set account_id = null where tenant_", "got None"],
        ),
        (
            "the guard of invitations",
            Sql("drop trigger guard on bidcad.invites"),
            check!(people::only_the_right_people_change_people),
            &["mia: insert into bidcad.invites (hash, tenant_id, mail, role", "got None"],
        ),
        (
            "the end of an invitation",
            All(&[InFunction("guard_membership()", "and i.expires_at > now()", ""), InFunction("guard_invite()", "old.expires_at <= now() or ", "")]),
            check!(people::joining_needs_an_invitation),
            &["too old", "got None"],
        ),
        (
            "the writer of an invitation",
            InFunction("guard_membership()", "(role = 'owner' or (role = 'administrator' and new.role = 'member'))", "true"),
            check!(people::joining_needs_an_invitation),
            &["written by a member", "got None"],
        ),
        (
            "the confirmed address",
            All(&[
                InFunction("guard_membership()", "and a.mail_confirmed_at is not null", ""),
                InFunction("guard_invite()", "and mail_confirmed_at is not null", ""),
            ]),
            check!(people::joining_needs_an_invitation),
            &["to an address that is not confirmed", "got None"],
        ),
        (
            "an invitation used up",
            InFunction("guard_membership()", "update invites set accepted_at = now() where hash = invited.hash;", ""),
            check!(people::joining_needs_an_invitation),
            &["error returned from database: not a seat of yours to give"],
        ),
        (
            "never coming back",
            InFunction("guard_membership()", "old.ended_at is not null and new is distinct from old", "false"),
            check!(people::only_the_right_people_change_people),
            &["Fred comes back", "got None"],
        ),
        (
            "the maker is there",
            Sql("drop trigger holder_is_there on bidcad.drawings"),
            check!(people::no_drawing_for_somebody_who_leaves),
            &["it did not wait for the other transaction"],
        ),
        (
            "go on in a live session",
            Sql("drop trigger session_is_live on bidcad.ai_connections"),
            check!(sessions::nothing_is_allowed_in_an_ended_session),
            &["it did not wait for the other transaction"],
        ),
        (
            "allow in a live session",
            Sql("drop trigger session_is_live on bidcad.oauth_requests"),
            check!(sessions::nothing_is_allowed_in_an_ended_session),
            &["it did not wait for the other transaction"],
        ),
        (
            "one payment for a period",
            Sql("alter table bidcad.payment_orders drop constraint one_payment_per_period"),
            check!(money::a_period_is_paid_once),
            &["insert into bidcad.payment_orders (tenant_id, purpose, price", "got None"],
        ),
        (
            "a paid order",
            Sql("drop trigger keep_order on bidcad.payment_orders"),
            check!(money::a_paid_order_is_not_rewritten),
            &["open to applied", "got None"],
        ),
        (
            "what was given back",
            InFunction("keep_order()", "new.given_back_cents < old.given_back_cents", "false"),
            check!(money::a_paid_order_is_not_rewritten),
            &["paid: given_back_cents = 99", "got None"],
        ),
        (
            "tax of a paid order",
            InFunction("keep_order()", "old.total_cents is not null and", "false and"),
            check!(money::a_paid_order_is_not_rewritten),
            &["open, paid with tax_cents = 0, total_cents = 24900", "got None"],
        ),
        (
            "blocked",
            Sql("drop trigger keep_blocked on bidcad.subscriptions"),
            check!(money::blocked_is_lifted_by_nobody),
            &["rita lifts it", "got None"],
        ),
        (
            "the bin and the pen",
            InFunction("drawing_changed()", "new.deleted_at is not null and old.deleted_at is null", "false"),
            check!(pens::the_bin_closes_the_pen),
            &["another way", "got \"open t 6\""],
        ),
        (
            "the bin asks who",
            All(&[
                InFunction("bin_drawing(uuid, boolean)", "((mine and holder_id = account()) or everything)", "true"),
                InFunction("bin_drawing(uuid, boolean)", "((mine and holder_id = account()) or everything)", "true"),
            ]),
            check!(pens::the_bin_closes_the_pen),
            &["carl in studio", "got [\"true\"]"],
        ),
        (
            "the bin takes the pen first",
            InFunction("bin_drawing(uuid, boolean)", "if away then perform close_pens(tenant(), null, of_drawing, interval '0'); end if;", ""),
            check!(pens::the_bin_closes_the_pen),
            &["error returned from database: deadlock detected"],
        ),
        (
            "the form of a password",
            Sql("alter table bidcad.accounts drop constraint accounts_password_hash_check"),
            check!(catalogue::secrets_are_never_stored_plain),
            &["insert into bidcad.accounts (mail, name, country, state, vau", "got None"],
        ),
        (
            "a mail given up",
            Sql("alter table bidcad.mail_outbox drop constraint mail_that_is_over_keeps_no_link"),
            check!(catalogue::secrets_are_never_stored_plain),
            &["insert into bidcad.mail_outbox (recipient, template, fields,", "got None"],
        ),
        (
            "networks in plain words",
            Sql("alter table bidcad.guess_counters drop constraint guess_counters_subject_check"),
            check!(catalogue::secrets_are_never_stored_plain),
            &["insert into bidcad.guess_counters (subject, window_start) va", "got None"],
        ),
        (
            "what functions may read",
            Sql("grant select on bidcad.sessions to bidcad_rules"),
            check!(catalogue::the_roles_of_the_server_are_small),
            &["the functions reach more than they use: [\"bidcad.sessions cookie_hash\", \"bidcad.sessions p"],
        ),
        (
            "nobody has to be said",
            InFunction("nobody()", "coalesce(current_setting('bidcad.nobody', true), '') = 'on'", "true"),
            check!(walls::a_forgotten_person_opens_nothing),
            &["select 'row' from bidcad.tenants", "got 1"],
        ),
        (
            "a person is never nobody",
            InFunction("nobody()", "account() is null and", ""),
            check!(walls::a_forgotten_person_opens_nothing),
            &["mia: select set_config('bidcad.nobody', 'on', true); update bidcad.tenants", "got 1"],
        ),
        (
            "a workspace of somebody",
            InPolicy("tenants", "make", "(( SELECT bidcad.account() AS account) IS NOT NULL)", "true"),
            check!(walls::a_forgotten_person_opens_nothing),
            &["insert into bidcad.tenants (id, kind, name)", "got None"],
        ),
        (
            "old keys, looked at",
            InPolicy("action_keys", "old_look", "( SELECT bidcad.nobody() AS nobody)", "true"),
            check!(walls::keys_and_openings_are_ones_own),
            &["mia's keys, and what is over", "got 2"],
        ),
        (
            "old keys, removed",
            InPolicy("action_keys", "old_remove", "( SELECT bidcad.nobody() AS nobody)", "true"),
            check!(walls::keys_and_openings_are_ones_own),
            &["mia clears what is over", "got 2"],
        ),
        (
            "a reminder in the right order",
            Sql("alter table bidcad.payment_reminders drop constraint sent_after_it_was_written"),
            check!(walls::proofs_stay),
            &["sent before it was written", "got None"],
        ),
        (
            "an administrator and another one",
            InFunction("guard_membership()", "(old.role = 'member' or old.account_id = account())", "old.role <> 'owner'"),
            check!(people::only_the_right_people_change_people),
            &["adam: update bidcad.memberships set ended_at = now()", "test.id('carl')", "got None"],
        ),
        (
            "the seat of another administrator",
            InFunction("guard_seat()", "(coalesce(its, 'member') = 'member' or old.account_id = account())", "coalesce(its, 'member') <> 'owner'"),
            check!(people::only_the_right_people_change_people),
            &["adam: update bidcad.seats set account_id = null", "test.id('carl')", "got None"],
        ),
        (
            "a seat for another administrator",
            InFunction("guard_seat()", "(its = 'member' or new.account_id = account())", "its <> 'owner'"),
            check!(people::only_the_right_people_change_people),
            &["adam: update bidcad.seats set account_id = test.id('nina')", "got None"],
        ),
        (
            "a seat by a job",
            InFunction("guard_seat()", "(a_job and its = 'owner' and", "(a_job and"),
            check!(people::only_the_right_people_change_people),
            &[": update bidcad.seats set account_id = test.id('nina')", "got None"],
        ),
        (
            "a seat that was paid",
            All(&[
                InFunction("guard_seat()", " and state in ('paid', 'applied')", ""),
                InFunction("guard_seat()", "bought <= (select count(*) from seats where tenant_id = new.tenant_id) then", "false then"),
            ]),
            check!(people::only_the_right_people_change_people),
            &["olga: insert into bidcad.seats (tenant_id, order_id, account_id)", "got None"],
        ),
        (
            "the writer has left",
            InFunction("guard_membership()", "account_id = invited.invited_by and ended_at is null", "account_id = invited.invited_by"),
            check!(people::joining_needs_an_invitation),
            &["written by an administrator who has left", "got None"],
        ),
        (
            "the seat of an invitation, later",
            InFunction("guard_seat()", "i.accepted_at = now()", "i.accepted_at is not null"),
            check!(people::joining_needs_an_invitation),
            &["the seat, later", "got None"],
        ),
        (
            "an invitation that is over",
            InFunction("guard_invite()", "(old.accepted_at is not null or old.void_at is not null) and new is distinct from old", "false"),
            check!(people::only_the_right_people_change_people),
            &["olga: update bidcad.invites set void_at = null", "got None"],
        ),
        (
            "an invitation begins open",
            All(&[
                Sql("grant insert (accepted_at) on bidcad.invites to bidcad_auth"),
                InFunction("guard_invite()", "new.accepted_at is not null or", ""),
            ]),
            check!(people::only_the_right_people_change_people),
            &["olga: insert into bidcad.invites", "accepted_at) values", "got None"],
        ),
        (
            "an invitation of the owner",
            InFunction("guard_invite()", "(my = 'administrator' and old.role = 'member')", "my = 'administrator'"),
            check!(people::only_the_right_people_change_people),
            &["adam: update bidcad.invites set void_at = now() where hash = test.hash('chief')", "got None"],
        ),
        (
            "replacing an invitation of the owner",
            InFunction("guard_invite()", "if my <> 'owner' and exists", "if false and exists"),
            check!(people::only_the_right_people_change_people),
            &["adam: insert into bidcad.invites", "'Y@example.test'", "got None"],
        ),
        (
            "one invitation for an address",
            All(&[
                InFunction(
                    "guard_invite()",
                    "where tenant_id = new.tenant_id and lower(mail) = lower(new.mail) and accepted_at is null and void_at is null;",
                    "where false;",
                ),
                Sql("drop index bidcad.one_open_invite"),
            ]),
            check!(people::a_goodbye_ends_every_invitation),
            &["replaces the older one", "first"],
        ),
        (
            "one invitation for an address, still",
            InFunction(
                "guard_invite()",
                "where tenant_id = new.tenant_id and lower(mail) = lower(new.mail) and accepted_at is null and void_at is null;",
                "where false;",
            ),
            check!(people::a_goodbye_ends_every_invitation),
            &["a newer one", "23505"],
        ),
        (
            "a goodbye withdraws invitations",
            InFunction(
                "guard_membership()",
                "update invites set void_at = now() where tenant_id = old.tenant_id",
                "update invites set void_at = now() where false",
            ),
            check!(people::a_goodbye_ends_every_invitation),
            &["withdraws what was written to him", "third"],
        ),
        (
            "an invitation older than the goodbye",
            InFunction("guard_membership()", "and i.created_at > coalesce(", "and '-infinity' < coalesce(now(), "),
            check!(people::a_goodbye_ends_every_invitation),
            &["with an older one", "got None"],
        ),
        (
            "the time of the goodbye",
            InFunction("guard_membership()", "new.ended_at := clock_timestamp();", ""),
            check!(people::a_goodbye_ends_every_invitation),
            &["with an older one", "got None"],
        ),
        (
            "the time of an invitation",
            Sql("grant insert (created_at) on bidcad.invites to bidcad_auth"),
            check!(people::a_goodbye_ends_every_invitation),
            &["an invitation of tomorrow", "got None"],
        ),
        (
            "a forgotten lock",
            InFunction("need_lock(uuid, uuid)", "if who is not null and", "if false and"),
            check!(people::a_forgotten_lock_is_refused),
            &["update bidcad.memberships set role = 'administrator'", "got None"],
        ),
        (
            "one lock for everybody",
            InFunction("lock_people(uuid[])", "if already <> '' and", "if false and"),
            check!(people::a_forgotten_lock_is_refused),
            &["select bidcad.lock_people(array[test.id('nina'), test.id('mia')]", "got None"],
        ),
        (
            "the lock itself",
            All(&[
                InFunction("lock_people(uuid[])", "order by id for no key update", "order by id"),
                InFunction(
                    "lock_people(uuid[])",
                    "perform 1 from sessions where account_id = any (everybody) and ended_at is null order by account_id for no key update;",
                    "",
                ),
            ]),
            check!(deadlocks::everybody_concerned_is_locked_at_once),
            &["it did not wait for the other transaction"],
        ),
        (
            "a drawing for somebody who is there",
            Sql("drop trigger receiver_is_there on bidcad.drawings"),
            check!(people::a_forgotten_lock_is_refused),
            &["mia is locked, carl receives", "got None"],
        ),
        (
            "a drawing for somebody who left",
            InFunction(
                "receiver_is_there()",
                "role_of(new.tenant_id, new.holder_id) is null",
                "coalesce(role_of(new.tenant_id, new.holder_id), '') is null",
            ),
            check!(people::a_forgotten_lock_is_refused),
            &["fred is locked, fred receives", "got None"],
        ),
        (
            "the bin and the membership",
            InFunction(
                "bin_drawing(uuid, boolean)",
                "perform 1 from memberships where tenant_id = tenant() and account_id = account() and ended_at is null for share;",
                "",
            ),
            check!(pens::the_bin_asks_when_the_right_is_settled),
            &["update bidcad.memberships", "it did not wait for the other transaction"],
        ),
        (
            "the bin and the seat",
            InFunction("bin_drawing(uuid, boolean)", "perform 1 from seats where tenant_id = tenant() and account_id = account() for share;", ""),
            check!(pens::the_bin_asks_when_the_right_is_settled),
            &["update bidcad.seats", "it did not wait for the other transaction"],
        ),
        (
            "an order begins open",
            Sql(
                "drop trigger keep_order on bidcad.payment_orders; create trigger keep_order before update on bidcad.payment_orders for each row when (current_user = 'bidcad_auth') execute function bidcad.keep_order()",
            ),
            check!(money::an_order_begins_open),
            &["'applied', 'q'", "got None"],
        ),
        (
            "the step that pays",
            InFunction("keep_order()", "if not (old.state = any (unpaid) and new.state = any (unpaid)) then", "if not old.state = any (unpaid) then"),
            check!(money::a_paid_order_is_not_rewritten),
            &["open, paid with purpose = 'seats'", "got None"],
        ),
        (
            "the address of a paid order",
            InFunction("keep_order()", "new.bill_state, ", "old.bill_state, "),
            check!(money::a_paid_order_is_not_rewritten),
            &["paid with bill_state = 'CA'", "got None"],
        ),
        (
            "until when it could be paid",
            InFunction("keep_order()", "new.payable_until, ", "old.payable_until, "),
            check!(money::a_paid_order_is_not_rewritten),
            &["paid with payable_until", "got None"],
        ),
        (
            "the number of the payment",
            InFunction("keep_order()", "old.provider_payment is not null and new.provider_payment is distinct from old.provider_payment", "false"),
            check!(money::a_paid_order_is_not_rewritten),
            &["open: provider_payment = 'q'", "got None"],
        ),
        (
            "a dispute about nothing",
            InFunction("keep_order()", "old.state = 'disputed' and new.given_back_cents >= new.total_cents", "false"),
            check!(money::a_paid_order_is_not_rewritten),
            &["a won dispute about nothing", "got None"],
        ),
        (
            "a charge without a number",
            Sql("alter table bidcad.payment_orders drop constraint paid_by_a_payment"),
            check!(money::a_paid_order_is_not_rewritten),
            &["failed, back without a number", "got None"],
        ),
        (
            "a payment in two orders",
            Sql("drop index bidcad.one_order_per_payment"),
            check!(money::an_order_begins_open),
            &["a payment in two orders", "got None"],
        ),
        (
            "as many seats as were paid",
            InFunction("guard_seat()", "bought <= (select", "bought < 0 and 0 = (select"),
            check!(money::an_order_gives_the_seats_it_paid_for),
            &["generate_series(1, 3)", "got None"],
        ),
        (
            "two payments at once",
            All(&[
                InFunction("lock_order(uuid)", "id = of_order for no key update", "id = of_order"),
                InFunction("lock_order(uuid)", "perform 1 from subscriptions where tenant_id = workspace for no key update;", ""),
                InFunction("guard_seat()", "state in ('paid', 'applied') for no key update", "state in ('paid', 'applied')"),
            ]),
            check!(money::an_order_gives_the_seats_it_paid_for),
            &["it did not wait for the other transaction"],
        ),
        (
            "the order of a seat",
            InFunction(
                "guard_seat()",
                "(new.id, new.tenant_id, new.order_id, new.created_at) is distinct from (old.id, old.tenant_id, old.order_id, old.created_at)",
                "false",
            ),
            check!(money::an_order_gives_the_seats_it_paid_for),
            &["update bidcad.seats set order_id = null", "got None"],
        ),
        (
            "the session of everybody concerned",
            InFunction(
                "lock_people(uuid[])",
                "perform 1 from sessions where account_id = any (everybody) and ended_at is null order by account_id for no key update;",
                "",
            ),
            check!(deadlocks::a_goodbye_meets_the_work_of_that_person),
            &["meanwhile select bidcad.bin_drawing", "got Some(\"40P01\"), want None"],
        ),
        (
            "no login meanwhile",
            InFunction("lock_people(uuid[])", "perform 1 from accounts where id = any (everybody) order by id for share;", ""),
            check!(deadlocks::a_goodbye_meets_the_work_of_that_person),
            &["a login: it did not wait for the other transaction"],
        ),
        (
            "the lock before the end",
            InFunction("lock_people(uuid[])", "already = '' and coalesce(current_setting('bidcad.ended', true), '') = 'on'", "false"),
            check!(people::a_forgotten_lock_is_refused),
            &["select bidcad.end_session(test.id('session mia'), 'by_us'); select bidcad.lock_people", "got None"],
        ),
        (
            "the end of somebody who was locked",
            InFunction("end_session(uuid, text)", "locked <> '' and", "false and"),
            check!(people::a_forgotten_lock_is_refused),
            &["lock_people(array[test.id('carl')]::uuid[])::text; select bidcad.end_session", "got None"],
        ),
        (
            "the bin and the session",
            InFunction(
                "bin_drawing(uuid, boolean)",
                "perform 1 from sessions where id = session() and account_id = account() and ended_at is null for share;",
                "",
            ),
            check!(pens::the_bin_asks_when_the_right_is_settled),
            &["update bidcad.sessions", "it did not wait for the other transaction"],
        ),
        (
            "the bin and the payment",
            InFunction("bin_drawing(uuid, boolean)", "perform 1 from subscriptions where tenant_id = tenant() for share;", ""),
            check!(pens::the_bin_asks_when_the_right_is_settled),
            &["update bidcad.subscriptions", "it did not wait for the other transaction"],
        ),
        (
            "the order before a seat",
            InFunction("guard_seat()", "new.order_id is not null and position(", "false and position("),
            check!(money::an_order_gives_the_seats_it_paid_for),
            &["lock_people(array[]::uuid[])::text; insert into bidcad.seats", "got None"],
        ),
        (
            "the order before the people",
            InFunction("lock_order(uuid)", "position(of_order::text in already) = 0 and", "false and"),
            check!(money::an_order_gives_the_seats_it_paid_for),
            &["lock_people(array[]::uuid[])::text; select bidcad.lock_order(test.id('order rival')); insert", "got None"],
        ),
        (
            "all seats of a workspace",
            InFunction("guard_seat()", "bought <= (select count(*) from seats where tenant_id = new.tenant_id) then", "false then"),
            check!(money::an_order_gives_the_seats_it_paid_for),
            &["the seats before: state = 'disputed'", "got None"],
        ),
        (
            "seats of a period that is over",
            InFunction("guard_seat()", "and period_end > now()", ""),
            check!(money::an_order_gives_the_seats_it_paid_for),
            &["the seats before: period_start = now() - interval '2 days'", "got None"],
        ),
        (
            "seats of a period to come",
            InFunction("guard_seat()", "and period_start <= now()", ""),
            check!(money::an_order_gives_the_seats_it_paid_for),
            &["the seats before: period_start = now() + interval '1 day'", "got None"],
        ),
        (
            "a period without an order",
            Sql("drop trigger keep_period on bidcad.subscriptions"),
            check!(money::active_is_paid_for),
            &["pending: active alone", "got None"],
        ),
        (
            "a period that is over",
            InFunction("keep_period()", "and period_end > now()", ""),
            check!(money::active_is_paid_for),
            &["a period that is over", "got None"],
        ),
        (
            "a period of an order for seats",
            InFunction("keep_period()", "and purpose in ('first', 'renewal')", ""),
            check!(money::active_is_paid_for),
            &["active, seats only", "got None"],
        ),
        (
            "exactly this period",
            InFunction("keep_period()", "and period_start = new.period_start and period_end = new.period_end", ""),
            check!(money::active_is_paid_for),
            &["pending: active, a day more", "got None"],
        ),
        (
            "a workspace begins without a payment",
            InFunction("keep_period()", "new.status <> 'pending' or", ""),
            check!(money::active_is_paid_for),
            &["insert into bidcad.subscriptions (tenant_id, status)", "got None"],
        ),
        (
            "given back in full",
            Sql("alter table bidcad.payment_orders drop constraint all_of_it_went_back"),
            check!(money::a_paid_order_is_not_rewritten),
            &["a part, and given back", "got None"],
        ),
        (
            "what somebody wrote",
            All(&[
                InFunction("guard_membership()", "(invited_by = old.account_id or lower(mail)", "(lower(mail)"),
                InFunction("guard_membership()", "(invited_by = old.account_id or lower(mail)", "(lower(mail)"),
            ]),
            check!(people::a_goodbye_ends_every_invitation),
            &["his invitation", "got false"],
        ),
    ]
}

/// The statements that take it out. They have to change something, or the test would prove nothing.
async fn take_out(w: &World, without: &Without) -> Result<String, String> {
    match without {
        Sql(sql) => Ok((*sql).to_owned()),
        InFunction(function, piece, other) => {
            let source: String = w.truth(&format!("select pg_get_functiondef('bidcad.{function}'::regprocedure)")).await;
            let changed = source.replacen(piece, other, 1);
            if changed == source { Err(format!("\"{piece}\" is not in {function}:\n{source}")) } else { Ok(changed) }
        }
        InPolicy(table, policy, piece, other) => {
            let (mut sql, mut anything) = (String::new(), false);
            for (column, clause) in [("polqual", "using"), ("polwithcheck", "with check")] {
                let says: Option<String> = w
                    .truth(&format!(
                        "select pg_get_expr({column}, polrelid) from pg_policy where polrelid = 'bidcad.{table}'::regclass and polname = '{policy}'"
                    ))
                    .await;
                let Some(says) = says else { continue };
                let changed = says.replace(piece, other);
                anything |= changed != says;
                sql += &format!(" {clause} ({changed})");
            }
            if anything {
                Ok(format!("alter policy {policy} on bidcad.{table}{sql}"))
            } else {
                Err(format!("\"{piece}\" is not in {policy} on {table}:{sql}"))
            }
        }
        All(_) => Err("one after the other".into()),
    }
}

#[tokio::test]
async fn every_check_fails_without_its_defence() {
    let mut wrong = Vec::new();
    for (name, without, check, says) in defences() {
        let Some(world) = World::new().await else { return };
        let mut out = Ok(());
        for piece in if let All(pieces) = &without { pieces } else { std::slice::from_ref(&without) } {
            out = match (out, take_out(&world, piece).await) {
                (Ok(()), Ok(sql)) => world.admin(&sql).await,
                (Err(e), _) | (_, Err(e)) => Err(e),
            };
        }
        match out {
            Err(e) => wrong.push(format!("{name}: could not be taken out: {e}")),
            Ok(()) => match check(&world).await {
                Ok(()) => wrong.push(format!("{name}: nobody noticed that it was gone")),
                Err(noticed) if !says.iter().all(|part| noticed.contains(part)) => {
                    wrong.push(format!("{name}: noticed for another reason: {noticed}"))
                }
                Err(noticed) => println!("without {name}: {}", noticed.lines().next().unwrap_or_default()),
            },
        }
        world.done().await;
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
