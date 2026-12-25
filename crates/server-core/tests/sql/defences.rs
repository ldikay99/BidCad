//! Every defence taken out once: the check that watches it has to fail (ADR-0009 §9.4, point 1).

use crate::world::*;
use crate::{catalogue, pens, sessions, walls};

/// What is taken out, and how.
enum Without {
    /// These statements.
    Sql(&'static str),
    /// This piece of a function (as PostgreSQL prints it), replaced by another.
    InFunction(&'static str, &'static str, &'static str),
    /// This piece of the condition of a policy: table, policy, piece, replacement.
    InPolicy(&'static str, &'static str, &'static str, &'static str),
}
use Without::*;

fn defences() -> Vec<(&'static str, Without, Check)> {
    vec![
        (
            "the policy of drawings",
            Sql("drop policy look on bidcad.drawings; create policy look on bidcad.drawings for select to bidcad_app using (true)"),
            check!(walls::wall_inside_company),
        ),
        ("row security of drawings", Sql("alter table bidcad.drawings disable row level security"), check!(walls::wall_inside_company)),
        ("row security of records", Sql("alter table bidcad.drawing_ops disable row level security"), check!(walls::wall_inside_company)),
        ("row security of versions", Sql("alter table bidcad.drawing_versions disable row level security"), check!(walls::wall_inside_company)),
        ("row security of files", Sql("alter table bidcad.blobs disable row level security"), check!(walls::wall_inside_company)),
        ("row security of files of versions", Sql("alter table bidcad.version_files disable row level security"), check!(walls::wall_inside_company)),
        ("row security of pens", Sql("alter table bidcad.drawing_leases disable row level security"), check!(walls::wall_inside_company)),
        ("row security of blocks", Sql("alter table bidcad.drawing_history disable row level security"), check!(walls::wall_inside_company)),
        (
            "the wall between workspaces",
            InPolicy("drawings", "look", "tenant_id = ( SELECT bidcad.tenant() AS tenant)", "true"),
            check!(walls::the_wall_between_workspaces_holds_alone),
        ),
        (
            "the wall inside the company",
            InPolicy("drawings", "look", "holder_id = ( SELECT bidcad.account() AS account)", "true"),
            check!(walls::wall_inside_company),
        ),
        (
            "the wall for changes",
            InPolicy("drawings", "change", "holder_id = ( SELECT bidcad.account() AS account)", "true"),
            check!(walls::only_who_may_edit_changes_a_drawing),
        ),
        (
            "the right to edit",
            Sql("insert into bidcad.drawing_rights (status, relation, seat, action) values ('read_only', 'holder', true, 'edit')"),
            check!(walls::only_who_may_edit_changes_a_drawing),
        ),
        (
            "the maker of a drawing",
            Sql(
                "drop policy make on bidcad.drawings; create policy make on bidcad.drawings for insert to bidcad_app with check (tenant_id = (select bidcad.tenant()) and (select bidcad.may('edit', 'holder')))",
            ),
            check!(walls::only_who_may_edit_changes_a_drawing),
        ),
        (
            "the seat",
            InFunction("may(text, text)", "r.seat = exists", "r.seat >= exists"),
            check!(catalogue::the_five_lines_are_equal_in_file_and_database),
        ),
        ("the role", InFunction("may(text, text)", "m.role = 'owner'", "true"), check!(walls::wall_inside_company)),
        ("the end of the membership", InFunction("may(text, text)", "m.ended_at is null", "true"), check!(walls::who_left_reads_nothing)),
        ("the end of the membership, log", InFunction("my_role()", "m.ended_at is null", "true"), check!(walls::who_left_reads_nothing)),
        ("the workspace of the seat", InFunction("may(text, text)", "p.tenant_id = m.tenant_id", "true"), check!(walls::who_left_reads_nothing)),
        ("the payment", InFunction("may(text, text)", "r.status = s.status", "true"), check!(walls::wall_inside_company)),
        ("the live session", InFunction("may(text, text)", "and l.ended_at is null", ""), check!(walls::a_closed_place_reads_nothing)),
        ("whose session it is", InFunction("may(text, text)", "and l.account_id = m.account_id", ""), check!(walls::a_missing_setting_shows_nothing)),
        (
            "nothing without a workspace",
            Sql(
                "drop policy look on bidcad.drawings; create policy look on bidcad.drawings for select to bidcad_app using ((select bidcad.tenant()) is null or tenant_id = (select bidcad.tenant()))",
            ),
            check!(walls::a_missing_setting_shows_nothing),
        ),
        (
            "nothing without an account",
            Sql(
                "drop policy look on bidcad.seats; create policy look on bidcad.seats for select to bidcad_auth using (tenant_id = coalesce((select bidcad.tenant()), tenant_id))",
            ),
            check!(walls::a_missing_setting_shows_nothing),
        ),
        (
            "the past of a drawing, records",
            InPolicy("drawing_ops", "look", "seq > d.holder_from_seq", "seq > 0"),
            check!(walls::receiver_sees_no_past),
        ),
        (
            "the past of a drawing, versions",
            InPolicy("drawing_versions", "look", "at_seq >= d.holder_from_seq", "at_seq >= 0"),
            check!(walls::receiver_sees_no_past),
        ),
        (
            "the past of a drawing, late work",
            InPolicy("drawing_versions", "look", "NOT drawing_versions.owner_only", "true"),
            check!(walls::receiver_sees_no_past),
        ),
        (
            "the past of a drawing, blocks",
            InPolicy("drawing_history", "look", "from_seq > d.holder_from_seq", "from_seq > 0"),
            check!(walls::receiver_sees_no_past),
        ),
        (
            "the rights of the role for content",
            Sql("grant insert on bidcad.drawing_ops to bidcad_app"),
            check!(catalogue::content_is_written_by_functions_only),
        ),
        ("the hash of the pen", Sql("grant select on bidcad.drawing_leases to bidcad_app"), check!(walls::the_roles_have_no_other_way)),
        (
            "ending a session by hand",
            Sql("grant update (ended_at, end_reason) on bidcad.sessions to bidcad_auth"),
            check!(walls::the_roles_have_no_other_way),
        ),
        (
            "the owner of the functions",
            Sql("alter function bidcad.close_pens(uuid, uuid, uuid, interval) owner to bidcad_owner"),
            check!(catalogue::functions_are_closed_by_default),
        ),
        ("the wall between companies", Sql("alter table bidcad.memberships disable row level security"), check!(walls::companies_are_apart_too)),
        (
            "changing only inside the workspace",
            Sql(
                "drop policy change on bidcad.memberships; create policy change on bidcad.memberships for update to bidcad_auth using (tenant_id = (select bidcad.tenant()) or account_id = (select bidcad.account()))",
            ),
            check!(walls::companies_are_apart_too),
        ),
        (
            "the address of an invitation",
            Sql("drop policy look on bidcad.invites; create policy look on bidcad.invites for select to bidcad_auth using (accepted_at is null)"),
            check!(walls::companies_are_apart_too),
        ),
        (
            "what an administrator reads",
            InPolicy("audit_log", "look", "kind = 'people'", "kind <> 'none'"),
            check!(walls::the_log_tells_each_what_is_theirs),
        ),
        (
            "a drawing in a line about people",
            Sql("alter table bidcad.audit_log drop constraint only_drawings_name_a_drawing"),
            check!(walls::the_log_tells_each_what_is_theirs),
        ),
        (
            "what we did, only by us",
            Sql(
                "drop policy add_any on bidcad.audit_log; create policy add_any on bidcad.audit_log for insert to bidcad_auth with check (tenant_id = (select bidcad.tenant()))",
            ),
            check!(walls::the_log_tells_each_what_is_theirs),
        ),
        (
            "why we did it",
            Sql("alter table bidcad.audit_log drop constraint support_says_what_and_why"),
            check!(walls::the_log_tells_each_what_is_theirs),
        ),
        (
            "proofs that stay",
            Sql(
                "grant delete on bidcad.accepted_texts to bidcad_auth; create policy gone on bidcad.accepted_texts for delete to bidcad_auth using (tenant_id = (select bidcad.tenant()))",
            ),
            check!(walls::proofs_stay),
        ),
        ("proofs of others", Sql("alter table bidcad.accepted_texts disable row level security"), check!(walls::proofs_stay)),
        (
            "not more back than paid",
            Sql("alter table bidcad.payment_orders drop constraint not_more_back_than_paid"),
            check!(walls::the_sums_of_an_order_fit),
        ),
        ("keys of others", Sql("alter table bidcad.action_keys disable row level security"), check!(walls::keys_and_openings_are_ones_own)),
        ("openings of others", Sql("alter table bidcad.new_browser_opens disable row level security"), check!(walls::keys_and_openings_are_ones_own)),
        (
            "forcing row security",
            Sql("alter table bidcad.seats no force row level security"),
            check!(catalogue::every_table_of_a_workspace_has_its_wall),
        ),
        ("a policy for each right", Sql("grant delete on bidcad.invites to bidcad_auth"), check!(catalogue::every_table_of_a_workspace_has_its_wall)),
        (
            "the workspace in every key",
            Sql("alter table bidcad.seats add foreign key (order_id) references bidcad.payment_orders (id)"),
            check!(catalogue::keys_contain_the_workspace),
        ),
        ("an index for every key", Sql("drop index bidcad.drawings_holder"), check!(catalogue::keys_contain_the_workspace)),
        ("the fixed search_path", Sql("alter function bidcad.may(text, text) reset search_path"), check!(catalogue::functions_are_closed_by_default)),
        (
            "closed functions",
            Sql("grant execute on function bidcad.end_session(uuid, text) to public"),
            check!(catalogue::functions_are_closed_by_default),
        ),
        (
            "closed functions of tomorrow",
            Sql("alter default privileges for role bidcad_owner grant execute on functions to public"),
            check!(catalogue::functions_are_closed_by_default),
        ),
        (
            "the file and the table",
            Sql("delete from bidcad.drawing_rights where status = 'disputed' and action = 'download' and relation = 'holder'"),
            check!(catalogue::the_five_lines_are_equal_in_file_and_database),
        ),
        ("one live session", Sql("drop index bidcad.one_live_session"), check!(sessions::two_live_sessions_are_impossible)),
        ("one last upload", Sql("drop index bidcad.one_last_upload"), check!(sessions::one_last_upload_and_not_two)),
        (
            "the end of the AI",
            InFunction("end_session(uuid, text)", "update ai_connections set active_session = null where active_session = of_session;", ""),
            check!(sessions::an_end_takes_everything_pending),
        ),
        (
            "the end of a sign-in",
            InFunction("end_session(uuid, text)", "session_id = of_session and used_at is null", "false"),
            check!(sessions::an_end_takes_everything_pending),
        ),
        ("the end of the pen", InFunction("end_session(uuid, text)", "perform close_pens", "-- "), check!(sessions::an_end_takes_everything_pending)),
        (
            "the end of uploads",
            InFunction("end_session(uuid, text)", "session_id = of_session and state = 'open'", "false"),
            check!(sessions::an_end_takes_everything_pending),
        ),
        ("no seconds for a thief", InFunction("end_session(uuid, text)", "'not_me', ", ""), check!(sessions::an_end_for_safety_leaves_no_seconds)),
        (
            "safety after another end",
            InFunction("end_session(uuid, text)", "if not ended and not coalesce(safety, false) then", "if not ended then"),
            check!(sessions::an_end_for_safety_leaves_no_seconds),
        ),
        (
            "one end",
            InFunction("end_session(uuid, text)", "where id = of_session and ended_at is null", "where id = of_session"),
            check!(sessions::a_session_ends_once),
        ),
        ("one pen", Sql("drop index bidcad.one_pen_per_session"), check!(pens::one_pen_for_one_session)),
        ("a lost seat closes the pen", Sql("drop trigger seat_closes_pen on bidcad.seats"), check!(pens::losing_the_right_closes_the_pen)),
        (
            "a lost membership closes the pen",
            Sql("drop trigger membership_closes_pen on bidcad.memberships"),
            check!(pens::losing_the_right_closes_the_pen),
        ),
        (
            "a failed payment closes the pen",
            Sql("drop trigger payment_closes_pen on bidcad.subscriptions"),
            check!(pens::losing_the_right_closes_the_pen),
        ),
        ("another holder closes the pen", Sql("drop trigger holder_closes_pen on bidcad.drawings"), check!(pens::losing_the_right_closes_the_pen)),
        (
            "no more time for a closing pen",
            InFunction("close_pens(uuid, uuid, uuid, interval)", "least(closes_at, clock_timestamp() + grace)", "clock_timestamp() + grace"),
            check!(pens::losing_the_right_closes_the_pen),
        ),
        ("the pen and the seat at once", Sql("drop trigger seat_closes_pen on bidcad.seats"), check!(pens::a_pen_never_outlives_its_right)),
        (
            "the pen and the end at once",
            InFunction("end_session(uuid, text)", "perform close_pens", "-- "),
            check!(pens::a_pen_never_outlives_its_right),
        ),
        (
            "the pen and the payment at once",
            Sql("drop trigger payment_closes_pen on bidcad.subscriptions"),
            check!(pens::a_pen_never_outlives_its_right),
        ),
        ("the pen and the holder at once", Sql("drop trigger holder_closes_pen on bidcad.drawings"), check!(pens::a_pen_never_outlives_its_right)),
        (
            "a record and the end at once",
            InFunction("end_session(uuid, text)", "perform close_pens", "-- "),
            check!(pens::a_record_and_the_end_at_once),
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
            let mut sql = String::new();
            for (column, clause) in [("polqual", "using"), ("polwithcheck", "with check")] {
                let says: Option<String> = w
                    .truth(&format!(
                        "select pg_get_expr({column}, polrelid) from pg_policy where polrelid = 'bidcad.{table}'::regclass and polname = '{policy}'"
                    ))
                    .await;
                let Some(says) = says else { continue };
                let changed = says.replace(piece, other);
                if changed == says {
                    return Err(format!("\"{piece}\" is not in {policy} on {table}:\n{says}"));
                }
                sql += &format!(" {clause} ({changed})");
            }
            Ok(format!("alter policy {policy} on bidcad.{table}{sql}"))
        }
    }
}

#[tokio::test]
async fn every_check_fails_without_its_defence() {
    let mut wrong = Vec::new();
    for (name, without, check) in defences() {
        let Some(world) = World::new().await else { return };
        let out = match take_out(&world, &without).await {
            Ok(sql) => world.admin(&sql).await,
            Err(e) => Err(e),
        };
        match out {
            Err(e) => wrong.push(format!("{name}: could not be taken out: {e}")),
            Ok(()) => match check(&world).await {
                Ok(()) => wrong.push(format!("{name}: nobody noticed that it was gone")),
                Err(noticed) => println!("without {name}: {}", noticed.lines().next().unwrap_or_default()),
            },
        }
        world.done().await;
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
