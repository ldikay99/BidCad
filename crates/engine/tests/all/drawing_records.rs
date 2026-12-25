//! Records of the history of a drawing ([`bidcad_engine::record`]): steps, groups, calls of an AI,
//! the Block Editor, hostile records and the stored samples of every format. That each command of
//! the registry can be played alone is checked in `registry_walk.rs`.

use bidcad_engine::record::{Kind, Record, Whole};
use bidcad_engine::{EngineError, Input, Session};
use bidcad_geom::Vec2;
use serde_json::{Value, json};

fn session() -> (Session, u64) {
    let mut s = Session::new();
    s.set_records(true);
    let uid = s.docs[0].uid;
    s.name_drawing(uid, "house", 0, 0).unwrap();
    (s, uid)
}

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn line(s: &mut Session, x: i32) -> String {
    run(s, "line", json!({"points": [[x, 0], [x, 10]]}))["handles"][0].as_str().unwrap().to_string()
}

/// A fresh engine with the drawing as it was kept, after these records.
fn played(from: &Whole, records: &[Record]) -> (Session, u64) {
    let mut s = Session::new();
    s.set_records(true);
    let i = s.open_whole(from, "house").unwrap();
    // Without the empty drawing it began with.
    let uid = s.docs[i].uid;
    s.docs.retain(|d| d.uid == uid);
    s.active = 0;
    for r in records {
        s.replay_record(r).unwrap_or_else(|e| panic!("{e}: {}", r.body));
    }
    (s, uid)
}

fn steps(records: &[Record]) -> Vec<(u64, u64, Kind, &str)> {
    records.iter().map(|r| (r.head.seq, r.head.step, r.head.kind, r.head.command.as_str())).collect()
}

fn objects(s: &Session) -> usize {
    s.doc().unwrap().entity_count()
}

#[test]
fn records_follow_each_other_and_say_what_happened() {
    let (mut s, uid) = session();
    let start = s.whole_drawing(uid).unwrap();
    line(&mut s, 1);
    line(&mut s, 2);
    run(&mut s, "zoom.extents", json!({}));
    run(&mut s, "undo", json!({"count": 2}));
    run(&mut s, "redo", json!({}));
    let r = s.take_records();
    assert_eq!(steps(&r), [(1, 1, Kind::Step, "line"), (2, 2, Kind::Step, "line"), (3, 3, Kind::Undo(2), "undo"), (4, 4, Kind::Redo(1), "redo")]);
    assert!(r.windows(2).all(|w| w[0].head.after == w[1].head.before) && r[0].head.before == start.digest);
    assert!(r.iter().all(|r| r.head.drawing == "house" && r.head.format == 1 && !r.head.snapshot));
    assert!(s.take_records().is_empty());
    let end = s.whole_drawing(uid).unwrap();
    let (mut p, uid) = played(&start, &r);
    assert_eq!(p.whole_drawing(uid).unwrap(), end);
    // It can undo and redo as the first one could.
    assert_eq!((p.docs[0].undo.len(), p.docs[0].redo.len()), (1, 1));
    // The history goes on where it was.
    line(&mut p, 9);
    assert_eq!(steps(&p.take_records()), [(5, 5, Kind::Step, "line")]);
}

#[test]
fn a_group_of_the_person_is_one_step_sent_as_it_goes() {
    let (mut s, uid) = session();
    let start = s.whole_drawing(uid).unwrap();
    line(&mut s, 0);
    run(&mut s, "undo", json!({"mode": "begin"}));
    line(&mut s, 1);
    let first = s.take_records();
    assert_eq!(steps(&first), [(1, 1, Kind::Step, "line"), (2, 2, Kind::Step, "line")]);
    line(&mut s, 2);
    run(&mut s, "undo", json!({"mode": "end"}));
    line(&mut s, 4);
    let rest = s.take_records();
    assert_eq!(steps(&rest), [(3, 2, Kind::Step, "line"), (4, 3, Kind::Step, "line")]);
    let all: Vec<Record> = first.iter().chain(&rest).cloned().collect();
    let (mut p, id) = played(&start, &all);
    assert_eq!(p.whole_drawing(id).unwrap(), s.whole_drawing(uid).unwrap());
    // One undo takes the whole group back.
    p.undo().unwrap();
    p.undo().unwrap();
    assert_eq!(objects(&p), 1);
    // The browser went away in the middle: the step ends there.
    let (mut p, _) = played(&start, &first);
    p.undo().unwrap();
    assert_eq!(objects(&p), 1);
    p.redo().unwrap();
    line(&mut p, 7);
    assert_eq!(steps(&p.take_records()), [(3, 3, Kind::Step, "line")]);
    // A second group right after the first is another step.
    for _ in 0..2 {
        run(&mut s, "undo", json!({"mode": "begin"}));
        line(&mut s, 8);
        line(&mut s, 9);
        run(&mut s, "undo", json!({"mode": "end"}));
    }
    assert_eq!(s.take_records().iter().map(|r| r.head.step).collect::<Vec<_>>(), [4, 4, 5, 5]);
    // Going back inside a group ends it and takes all of it back.
    let start = s.whole_drawing(uid).unwrap();
    run(&mut s, "undo", json!({"mode": "begin"}));
    line(&mut s, 8);
    line(&mut s, 9);
    run(&mut s, "u", json!({}));
    line(&mut s, 7);
    let r = s.take_records();
    assert_eq!(steps(&r).iter().map(|r| (r.1, r.2)).collect::<Vec<_>>(), [(6, Kind::Step), (6, Kind::Step), (7, Kind::Undo(1)), (8, Kind::Step)]);
    let (mut p, id) = played(&start, &r);
    assert_eq!(p.whole_drawing(id).unwrap(), s.whole_drawing(uid).unwrap());
}

#[test]
fn a_call_of_an_ai_is_one_step_and_one_record() {
    let (mut s, uid) = session();
    let start = s.whole_drawing(uid).unwrap();
    line(&mut s, 0);
    let house = |s: &mut Session| -> Result<usize, EngineError> {
        for x in 0..50 {
            s.execute("line", &json!({"points": [[x, 0], [x, 10]]}))?;
        }
        s.execute("layer.set", &json!({"name": "0", "color": "#aa3311"}))?;
        Ok(50)
    };
    assert_eq!(s.one_step("ai", "Assistant", house).unwrap(), 50);
    let r = s.take_records();
    assert_eq!(steps(&r), [(1, 1, Kind::Step, "line"), (2, 2, Kind::Step, "ai")]);
    assert_eq!(r[1].head.label, "Assistant");
    assert_eq!((objects(&s), s.docs[0].undo.len()), (51, 2));
    let (mut p, id) = played(&start, &r);
    assert_eq!(p.whole_drawing(id).unwrap(), s.whole_drawing(uid).unwrap());
    assert_eq!(s.undo().unwrap().as_deref(), Some("Assistant"));
    assert_eq!(objects(&s), 1);
    s.redo().unwrap();
    s.finish_records();
    assert!(s.take_records().is_empty());

    // One that fails leaves nothing behind.
    let (digest, undo) = (s.whole_drawing(uid).unwrap(), s.docs[0].undo.len());
    let failed = s.one_step("ai", "Assistant", |s| {
        house(s)?;
        s.execute("u", &json!({}))?;
        s.execute("new", &json!({}))?;
        s.start("line")?;
        s.execute("nonsense", &json!({}))
    });
    assert!(failed.is_err());
    assert!(s.take_records().is_empty() && s.running.is_none());
    assert_eq!((s.docs.len(), s.docs[0].undo.len()), (1, undo));
    assert_eq!(s.whole_drawing(uid).unwrap(), digest);

    // Inside a group of the person it is part of that group, which goes on.
    run(&mut s, "undo", json!({"mode": "begin"}));
    line(&mut s, 60);
    s.one_step("ai", "Assistant", house).unwrap();
    line(&mut s, 61);
    run(&mut s, "undo", json!({"mode": "end"}));
    let r = s.take_records();
    assert_eq!(steps(&r), [(3, 3, Kind::Step, "line"), (4, 3, Kind::Step, "ai"), (5, 3, Kind::Step, "line")]);
    s.undo().unwrap();
    assert_eq!(objects(&s), 51);
    // Not while a command waits.
    s.start("line").unwrap();
    assert!(s.one_step("ai", "Assistant", house).is_err());
}

#[test]
fn commands_on_the_command_line_and_lisp_are_one_record_each() {
    let (mut s, uid) = session();
    let start = s.whole_drawing(uid).unwrap();
    s.start("line").unwrap();
    for i in 0..5 {
        s.input(Input::Point(Vec2::new(f64::from(i), f64::from(i * i) / 3.0))).unwrap();
        assert!(s.take_records().is_empty());
    }
    // A whole drawing taken now is that of the last record, not of the unfinished command.
    assert_eq!(s.whole_drawing(uid).unwrap(), start);
    s.input(Input::Enter).unwrap();
    run(&mut s, "lisp", json!({"code": "(progn (command \"_.circle\" '(0 0) 5) (command \"_.circle\" '(9 0) 5))"}));
    let r = s.take_records();
    assert_eq!(r.len(), 2, "{:?}", steps(&r));
    let (mut p, id) = played(&start, &r);
    assert_eq!(p.whole_drawing(id).unwrap(), s.whole_drawing(uid).unwrap());
    assert_eq!(objects(&p), 6);
}

#[test]
fn work_in_the_block_editor_is_kept_before_it_is_saved() {
    let (mut s, uid) = session();
    let h = line(&mut s, 0);
    run(&mut s, "block", json!({"name": "DOOR", "base": [0, 0], "handles": [h], "keep": "convert"}));
    s.take_records();
    let start = s.whole_drawing(uid).unwrap();
    let mut all = Vec::new();
    let mut after_each = |s: &mut Session, id: &str, p: Value, records: usize| {
        run(s, id, p);
        let r = s.take_records();
        assert_eq!(r.len(), records, "{id}");
        all.extend(r);
        let (mut p, id) = played(&start, &all);
        assert_eq!(p.whole_drawing(id).unwrap(), s.whole_drawing(uid).unwrap());
        assert_eq!(p.docs[0].block_edit.is_some(), s.docs[0].block_unsaved() || (p.docs[0].block_edit.is_some() && s.docs[0].block_edit.is_some()));
        // Kept whole at this point, too.
        let w = s.whole_drawing(uid).unwrap();
        let (mut q, id) = played(&w, &[]);
        assert_eq!(q.whole_drawing(id).unwrap(), w);
        p
    };
    after_each(&mut s, "bedit", json!({"name": "DOOR"}), 0);
    after_each(&mut s, "circle", json!({"center": [1, 1], "radius": 2}), 1);
    after_each(&mut s, "line", json!({"points": [[5, 5], [6, 6]]}), 1);
    after_each(&mut s, "u", json!({}), 1);
    let mut p = after_each(&mut s, "bsave", json!({}), 1);
    // The one that was opened again can save and close as well.
    run(&mut p, "bclose", json!({"save": true}));
    assert_eq!(p.doc().unwrap().block("DOOR").unwrap().entities.len(), 2);
    after_each(&mut s, "bclose", json!({"save": true}), 1);
}

#[test]
fn a_step_is_taken_back_after_the_drawing_was_opened_again() {
    let (mut s, uid) = session();
    let h = line(&mut s, 3);
    run(&mut s, "move", json!({"handles": [h], "delta": [0.1, 0.2]}));
    run(&mut s, "erase", json!({"handles": [h]}));
    let before = s.take_records();
    let kept = s.whole_drawing(uid).unwrap();
    // Its undo stack begins before what was kept.
    run(&mut s, "undo", json!({"count": 3}));
    let undo = s.take_records();
    assert_eq!(undo.len(), 1);
    let (mut p, id) = played(&kept, &undo);
    let now = p.whole_drawing(id).unwrap();
    assert_eq!(now, s.whole_drawing(uid).unwrap());
    assert_eq!(now.digest, before[0].head.before);
    // There it is a step of its own, which can be undone.
    p.undo().unwrap();
    assert_eq!(p.docs[0].doc.digest(&mut Default::default()), kept.digest);
}

#[test]
fn a_step_that_is_too_large_is_a_head_and_a_whole_drawing() {
    let (mut s, uid) = session();
    let start = s.whole_drawing(uid).unwrap();
    line(&mut s, 1);
    let first = s.take_records().remove(0);
    s.set_record_limit(60);
    line(&mut s, 2);
    let r = s.take_records().remove(0);
    assert!(r.head.snapshot && r.body.is_empty() && (r.head.seq, r.head.step) == (2, 2));
    let w = s.whole_drawing(uid).unwrap();
    assert_eq!((w.seq, w.digest), (2, r.head.after));
    let (mut p, _) = played(&start, &[first]);
    assert!(p.replay_record(&r).unwrap_err().to_string().contains("whole drawing"));
    // What comes later goes on from the whole drawing, which is there also after the next step.
    s.set_record_limit(10_000);
    line(&mut s, 3);
    let r = s.take_records();
    assert_eq!(s.whole_after(uid, 2).unwrap(), w);
    assert!(s.whole_after(uid, 2).is_err() && s.whole_after(uid, 3).is_err());
    let (mut p, id) = played(&w, &r);
    assert_eq!(p.whole_drawing(id).unwrap(), s.whole_drawing(uid).unwrap());
}

/// Taking a large move back is as short as making it, and as exact: only points whose last bit came
/// out differently are named.
#[test]
fn moving_a_large_fill_there_and_back_is_short() {
    let (mut s, uid) = session();
    let points: Vec<[f64; 2]> = (0..4000).map(|i| f64::from(i) * 0.001_570_8).map(|a| [a * 731.7 + 1.0 / 3.0, a * (6.5 - a) * 97.3 + 0.1]).collect();
    let pline = run(&mut s, "pline", json!({"vertices": points, "closed": true}))["handle"].as_str().unwrap().to_string();
    let fill = run(&mut s, "hatch", json!({"handles": [pline], "pattern": "SOLID"}));
    let lines: Vec<String> = (0..200).map(|x| line(&mut s, x)).collect();
    let mut all = lines;
    all.extend([pline, fill["handle"].as_str().unwrap().to_string()]);
    s.set_record_limit(usize::MAX);
    s.take_records();
    let kept = s.whole_drawing(uid).unwrap();
    let mut all_records = Vec::new();
    for (id, p) in [
        ("move", json!({"handles": all, "delta": [0.1, 1234.567]})),
        ("rotate", json!({"handles": all, "base": [3, 4], "angle": 33})),
        ("scale", json!({"handles": all, "base": [3, 4], "factor": 1.1})),
    ] {
        run(&mut s, id, p);
        run(&mut s, "u", json!({}));
        run(&mut s, "redo", json!({}));
        run(&mut s, "u", json!({}));
        let r = s.take_records();
        let sizes: Vec<usize> = r.iter().map(|r| r.body.len()).collect();
        assert!(sizes[0] < 1_000 && sizes[2] < 1_000, "{id}: {sizes:?}");
        // Written out it would be about 500,000 bytes.
        assert!(sizes[1] < 200_000 && sizes[1] == sizes[3], "{id}: {sizes:?} of {}", kept.body.len());
        all_records.extend(r);
    }
    let (mut p, id) = played(&kept, &all_records);
    assert_eq!(p.whole_drawing(id).unwrap(), s.whole_drawing(uid).unwrap());
}

/// The same for 3D objects: the place of each is a list of numbers.
#[test]
fn moving_many_3d_objects_is_short() {
    let (mut s, uid) = session();
    let all: Vec<String> = (0..300)
        .map(|i| {
            let r = run(&mut s, "box", json!({"at": [f64::from(i) * 1.7 + 0.1, f64::from(i % 17) / 3.0, 0], "size": [1, 1, 1]}));
            r["handle"].as_str().or(r["handles"][0].as_str()).unwrap().to_string()
        })
        .collect();
    s.take_records();
    let kept = s.whole_drawing(uid).unwrap();
    run(&mut s, "move", json!({"handles": all, "delta": [12.345, 6.7]}));
    run(&mut s, "u", json!({}));
    run(&mut s, "3dmove", json!({"handles": all, "by": [0.1, 0.2, 0.3]}));
    run(&mut s, "u", json!({}));
    let r = s.take_records();
    let sizes: Vec<usize> = r.iter().map(|r| r.body.len()).collect();
    assert!(
        sizes[0] < 1_000 && sizes[2] < 1_000 && sizes[1] < 9_000 && sizes[3] < 9_000,
        "{sizes:?} {}",
        r[1].body.chars().take(900).collect::<String>()
    );
    let (mut p, id) = played(&kept, &r);
    assert_eq!(p.whole_drawing(id).unwrap(), s.whole_drawing(uid).unwrap());
}

/// A whole drawing written in slices while somebody goes on drawing is the one at the start.
#[test]
fn a_whole_drawing_is_written_between_commands() {
    let (mut s, uid) = session();
    let hs: Vec<String> = (0..300).map(|x| line(&mut s, x)).collect();
    run(&mut s, "block", json!({"name": "DOOR", "base": [0, 0], "handles": [hs[0]], "keep": "convert"}));
    run(&mut s, "bedit", json!({"name": "DOOR"}));
    run(&mut s, "circle", json!({"center": [1, 1], "radius": 2}));
    s.take_records();
    let whole = s.whole_drawing(uid).unwrap();
    let mut w = s.start_whole(uid).unwrap();
    let (mut body, mut pieces) = (String::new(), 0);
    while let Some(piece) = w.next(2_000).unwrap() {
        body.push_str(&piece);
        pieces += 1;
        match pieces {
            3 => _ = run(&mut s, "bclose", json!({"save": true})),
            5 => _ = run(&mut s, "erase", json!({"handles": [hs[7]]})),
            n => _ = line(&mut s, n),
        }
        s.take_records();
    }
    assert!(pieces > 10);
    assert_eq!(w.finish(body).unwrap(), whole);
    let (mut p, id) = played(&whole, &[]);
    assert_eq!(p.whole_drawing(id).unwrap(), whole);
    assert!(s.start_whole(uid).unwrap().finish(String::new()).is_err());
}

/// Whatever opens can be kept: what the file reader makes of odd and damaged files passes the check
/// that records and whole drawings go through, and drawing it ends.
#[test]
fn every_drawing_the_file_reader_gives_can_be_kept() {
    let entities = |list: &str| format!("0\nSECTION\n2\nENTITIES\n{list}0\nENDSEC\n0\nEOF\n");
    let line = |h: &str, x: &str| format!("0\nLINE\n5\n{h}\n8\n0\n10\n{x}\n20\n0\n11\n1\n21\n1\n");
    let insert = |h: &str| format!("0\nINSERT\n5\n{h}\n2\nA\n10\n1e12\n20\n0\n41\n1e9\n70\n30000\n71\n30000\n44\n1\n45\n1\n");
    let own = (0..30).map(|i| insert(&format!("{:X}", 0x100 + i))).collect::<String>();
    let cyclic = format!(
        "0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n2\nA\n10\n0\n20\n0\n{}{own}0\nENDBLK\n0\nENDSEC\n{}",
        line("20", "0"),
        entities(&(insert("20") + &line("20", "1")))
    );
    let mut files: Vec<(String, Vec<u8>)> = vec![
        ("empty".into(), entities("").into_bytes()),
        ("the largest coordinates".into(), entities(&(line("1F", "1e12") + &line("20", "-1e12"))).into_bytes()),
        (
            "the same handle twice, and none".into(),
            entities(&(line("1F", "1") + &line("1F", "2") + &line("0", "3") + &line("FFFFFFFFFFFFFFFF", "4"))).into_bytes(),
        ),
        (
            "a turned plane".into(),
            entities("0\nCIRCLE\n5\n21\n8\n0\n10\n1e12\n20\n1e12\n30\n1e12\n40\n1e12\n210\n0.5\n220\n0.5\n230\n0.7\n").into_bytes(),
        ),
        ("a block in itself".into(), cyclic.into_bytes()),
        ("not a drawing".into(), b"0\nEOF\n".to_vec()),
    ];
    for name in ["mechanical-assembly", "residential-building", "subdivision-site-plan"] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../apps/web/public/samples/{name}.dxf"));
        files.push((name.into(), std::fs::read(path).unwrap()));
    }
    for (name, bytes) in files {
        let Ok(d) = bidcad_io::read(&bytes, "in.dxf") else { continue };
        let mut s = Session::new();
        let i = s.open_drawing(d, "in", None);
        s.set_records(true);
        let uid = s.docs[i].uid;
        let w = s.whole_drawing(uid).unwrap();
        let mut p = Session::new();
        p.set_records(true);
        let i = p.open_whole(&w, "kept").unwrap_or_else(|e| panic!("{name}: {e}"));
        let uid = p.docs[i].uid;
        assert_eq!(p.whole_drawing(uid).unwrap(), w, "{name}");
        let d = p.docs[i].doc.clone();
        let _ = (d.extents(&bidcad_doc::Space::Model), bidcad_engine::render::build(&d, &bidcad_doc::Space::Model, &Default::default()));
    }
}

/// The same with every kind of number in a file made as large, as small and as wrong as it gets.
#[test]
fn a_drawing_from_a_file_with_odd_numbers_can_be_kept() {
    let mut s = Session::new();
    for (id, p) in [
        ("line", json!({"points": [[0, 0], [10, 5]]})),
        ("circle", json!({"center": [3, 4], "radius": 2})),
        ("rectangle", json!({"p1": [0, 0], "p2": [9, 9]})),
        ("text", json!({"at": [1, 1], "height": 2, "text": "A"})),
        ("mtext", json!({"at": [1, 1], "height": 2, "text": "A"})),
        ("box", json!({"at": [0, 0, 0], "size": [2, 2, 2]})),
        ("layout.new", json!({"name": "Plan"})),
    ] {
        let _ = s.execute(id, &p);
    }
    let text = bidcad_io::write_dxf(&s.docs[s.active].doc);
    let lines: Vec<&str> = text.lines().collect();
    // One place of each: the record it is in, and its group code.
    let (mut places, mut record) = (std::collections::BTreeMap::new(), "");
    for (i, pair) in lines.chunks(2).enumerate() {
        let [code, value] = pair else { break };
        if matches!(code.trim(), "0" | "9") {
            record = value.trim();
        }
        if value.contains('.') && value.trim().parse::<f64>().is_ok() {
            places.entry((record, code.trim())).or_insert(i * 2 + 1);
        }
    }
    assert!(places.len() > 100, "{}", places.len());
    let mut opened = 0;
    for (what, at) in places {
        for value in ["1e308", "-1e308", "nan", "0"] {
            let mut lines = lines.clone();
            lines[at] = value;
            let Ok(d) = bidcad_io::read(lines.join("\n").as_bytes(), "odd.dxf") else { continue };
            let mut s = Session::new();
            let i = s.open_drawing(d, "odd", None);
            s.set_records(true);
            let uid = s.docs[i].uid;
            let w = s.whole_drawing(uid).unwrap();
            let mut p = Session::new();
            p.set_records(true);
            p.open_whole(&w, "kept").unwrap_or_else(|e| panic!("{what:?} = {value}: {e}"));
            opened += 1;
        }
    }
    assert!(opened > 400, "{opened}");
}

/// A picture is in the record of the step that adds it, and in no later one.
#[test]
fn a_picture_travels_once() {
    let (mut s, uid) = session();
    let start = s.whole_drawing(uid).unwrap();
    s.set_record_limit(usize::MAX);
    run(&mut s, "picture.add", json!({"name": "first", "data": crate::picture_files::PNG}));
    run(&mut s, "picture.add", json!({"name": "second", "data": crate::picture_files::PNG}));
    run(&mut s, "wall", json!({"points": [[0, 0], [200, 0]], "thickness": 8, "height": 100}));
    run(&mut s, "material.new", json!({"name": "Poster", "color": "#336699"}));
    let r = s.take_records();
    let has = |r: &Record| r.body.matches("iVBORw0KGgo").count();
    assert_eq!(r.iter().map(has).collect::<Vec<_>>(), [1, 1, 0, 0]);
    let (mut p, id) = played(&start, &r);
    assert_eq!(p.whole_drawing(id).unwrap(), s.whole_drawing(uid).unwrap());
}

#[test]
fn what_does_not_follow_or_does_not_fit_changes_nothing() {
    let (mut s, uid) = session();
    let h = line(&mut s, 0);
    let start = s.whole_drawing(uid).unwrap();
    s.take_records();
    line(&mut s, 5);
    let good = s.take_records().remove(0);
    let (mut p, id) = played(&start, &[]);
    let same = |p: &mut Session| {
        assert_eq!(p.whole_drawing(id).unwrap(), start);
        assert!(p.docs[0].undo.is_empty() && p.docs.len() == 1);
    };
    let bodies = [
        String::new(),
        "{}".into(),
        "[".repeat(100_000),
        "null".into(),
        good.body.replace("\"x\":5.0", "\"x\":6.0"),
        good.body.replace("5.0", "1e999"),
        good.body.replace("5.0", "1e300"),
        good.body.replace("5.0", "\"5\""),
        r#"{"change":{"tables":{"layers":{"~":[-1]}}}}"#.into(),
        r#"{"change":{"layouts":[]}}"#.into(),
        r#"{"change":{"unknown":1}}"#.into(),
        r#"{"editor":{"is":"closed"}}"#.into(),
        r#"{"editor":{"is":"edited","name":"X"}}"#.into(),
        format!(
            r#"{{"change":{{"model":{{"placed":[{{"items":[{{"h":4503599627370495,"of":[{},1]}}]}}]}}}}}}"#,
            u64::from_str_radix(&h, 16).unwrap()
        ),
    ];
    for b in &bodies {
        let r = Record { body: b.clone(), ..good.clone() };
        assert!(p.replay_record(&r).is_err(), "{}", b.chars().take(200).collect::<String>());
        same(&mut p);
    }
    type Spoil = fn(&mut Record);
    let heads: [Spoil; 7] = [
        |r| r.head.seq += 1,
        |r| r.head.step += 1,
        |r| r.head.before.0 ^= 1,
        |r| r.head.after.0 ^= 1,
        |r| r.head.drawing = "other".into(),
        |r| r.head.format = 0,
        |r| r.head.format = 2,
    ];
    for f in heads {
        let mut r = good.clone();
        f(&mut r);
        let e = p.replay_record(&r).unwrap_err().to_string();
        assert!(r.head.format != 2 || e.contains("newer version"), "{e}");
        same(&mut p);
    }
    for f in
        [|w: &mut Whole| w.digest.0 ^= 1, |w: &mut Whole| w.format = 9, |w: &mut Whole| w.body = "{}".into(), |w: &mut Whole| w.body.truncate(500)]
    {
        let mut w = start.clone();
        f(&mut w);
        assert!(Session::new().open_whole(&w, "x").is_err());
    }
    // The wrong steps did no harm: the right one still fits.
    p.replay_record(&good).unwrap();
}

/// The format is for ever: what was kept by any version opens and plays today. A new format adds a
/// file here and never touches the ones before it (`BIDCAD_WRITE_RECORD_SAMPLE=1` writes the one of
/// the newest format, only when there is none yet).
#[test]
fn every_released_format_is_still_read() {
    #[derive(serde::Serialize, serde::Deserialize)]
    struct Sample {
        whole: Whole,
        records: Vec<Record>,
        end: String,
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/all/records");
    let newest = dir.join(format!("v{}.json", bidcad_engine::record::FORMAT));
    if std::env::var_os("BIDCAD_WRITE_RECORD_SAMPLE").is_some() && !newest.exists() {
        let (mut s, uid) = session();
        run(&mut s, "layer.new", json!({"name": "WALLS", "color": "#aa3311"}));
        let h = line(&mut s, 0);
        run(&mut s, "circle", json!({"center": [1.1, 2.2], "radius": 3.3}));
        run(&mut s, "text", json!({"at": [1, 12], "height": 2, "text": "Room \u{e4}"}));
        run(&mut s, "block", json!({"name": "DOOR", "base": [0, 0], "handles": [h], "keep": "convert"}));
        s.take_records();
        let whole = s.whole_drawing(uid).unwrap();
        let all: Vec<String> = s.doc().unwrap().model.iter().map(|e| e.handle.hex()).collect();
        run(&mut s, "move", json!({"handles": all, "delta": [0.1, 0.2]}));
        run(&mut s, "copy", json!({"handles": all, "delta": [7.7, 0]}));
        run(&mut s, "rotate", json!({"handles": all, "base": [1, 1], "angle": 33}));
        run(&mut s, "wall", json!({"points": [[0, 200], [200, 200]], "thickness": 8, "height": 100}));
        run(&mut s, "erase", json!({"handles": [all[0]]}));
        run(&mut s, "undo", json!({"count": 2}));
        let records = s.take_records();
        let end = s.whole_drawing(uid).unwrap().digest.to_string();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&newest, serde_json::to_string_pretty(&Sample { whole, records, end }).unwrap() + "\n").unwrap();
    }
    for v in 1..=bidcad_engine::record::FORMAT {
        let text = std::fs::read_to_string(dir.join(format!("v{v}.json"))).unwrap_or_else(|e| panic!("no sample of format {v}: {e}"));
        let sample: Sample = serde_json::from_str(&text).unwrap();
        let (mut s, uid) = played(&sample.whole, &sample.records);
        assert_eq!(s.whole_drawing(uid).unwrap().digest.to_string(), sample.end, "format {v}");
        assert!(sample.records.iter().all(|r| r.head.format == v) && sample.records.len() > 5);
    }
}
