//! The 3D building tools: a few orthogonal tools over the engine's building commands, with
//! strict argument schemas, short readable answers, results as structured content, and large
//! results paged or trimmed with a note.

use serde_json::{Map, Value, json};

use crate::backend::Backend;
use crate::render;
use crate::schema;

/// Most characters of one readable answer.
const MAX_TEXT: usize = 120_000;
/// Most entries of a list in an answer.
const MAX_ROWS: usize = 500;
/// Most lines of problems or advice in the readable answer.
const MAX_LINES: usize = 40;
/// Most bytes of files returned inside an answer instead of saved to a path.
const MAX_INLINE_BYTES: u64 = 4 << 20;
/// Largest side and most pixels of a picture returned to the caller.
const IMAGE_SIDE: u64 = 2048;
const IMAGE_PIXELS: u64 = 2048 * 1152;

const HELP_TOPICS: [&str; 14] = [
    "overview",
    "document",
    "walls",
    "openings",
    "rooms",
    "roofs",
    "stairs",
    "furniture",
    "services",
    "lights",
    "cameras",
    "materials",
    "examples",
    "components",
];

fn object(properties: Value, required: &[&str]) -> Value {
    let mut s = json!({"type": "object", "properties": properties, "additionalProperties": false});
    if !required.is_empty()
        && let Some(o) = s.as_object_mut()
    {
        o.insert("required".into(), json!(required));
    }
    s
}

fn tool(name: &str, title: &str, description: &str, input: Value, read_only: bool, destructive: bool, idempotent: bool) -> Value {
    json!({
        "name": name, "title": title, "description": description, "inputSchema": input,
        "annotations": {
            "title": title, "readOnlyHint": read_only, "destructiveHint": destructive, "idempotentHint": idempotent,
            "openWorldHint": false
        }
    })
}

/// The definitions of the 3D tools.
pub fn definitions() -> Vec<Value> {
    let point = json!({"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 3});
    let flag = |about: &str| json!({"type": "boolean", "description": about});
    let length = |about: &str| json!({"type": ["number", "string"], "description": about});
    vec![
        tool(
            "model_help",
            "How to describe a building",
            "Start here for 3D. Explains the one JSON document that model_apply takes: rules, fields, examples and schema, by topic. \
             The working loop is: model_help, then model_apply with dryRun: true, then model_apply, then model_render to look, \
             fix what `problems` and `advice` name, and model_export. A 2D floor plan already in the drawing becomes a model with \
             model_from_plan instead. Examples: {} (overview); {\"topic\": \"walls\"}; {\"topic\": \"examples\", \"example\": \"house\"}; \
             {\"topic\": \"document\", \"schema\": true}; {\"topic\": \"components\", \"search\": \"sofa\"}.",
            object(
                json!({
                    "topic": {"type": "string", "enum": HELP_TOPICS, "description": "Default overview; components lists the library."},
                    "schema": flag("Include the JSON schema of the topic."),
                    "example": {"type": "string", "enum": ["room", "change", "house"], "description": "A whole working document."},
                    "search": {"type": "string", "description": "Words to look for, with topic components."}
                }),
                &[],
            ),
            true,
            false,
            true,
        ),
        tool(
            "model_from_plan",
            "3D from a floor plan",
            "Turn the 2D floor plan of the drawing (open it with `open`) into walls, doors, windows, floors, a roof and furniture, \
             in one undo step. The plan stays. After the plan changed, send update: true: only what differs in the plan is \
             changed in the model, and what was changed, added or erased by hand stays; read `changes` and `conflicts`. Without \
             it, running again replaces what it made before, unless keep is true. Read \
             `warnings`, `doubtful` and `leftOut`, then look with model_render and correct with model_apply. \
             Examples: {\"preview\": true}; {\"roof\": \"gable\", \"wallHeight\": 2.7}; {\"update\": true}.",
            object(
                json!({
                    "preview": flag("Only report what would be made."),
                    "keep": flag("Do not replace what an earlier run made."),
                    "update": flag("Carry the changes of the plan over to the model that was made from it, with the settings it was made with."),
                    "restore": flag("With update: also bring back what was erased from the model by hand."),
                    "follow": flag("Keep the model up to date by itself from here on, whenever the plan changes."),
                    "units": {"type": "string", "enum": ["m", "cm", "mm", "ft", "in", "drawing"], "description": "Unit of the lengths here; default m."},
                    "wallHeight": length("Height of the walls; default from the levels of the plan, else 2.7 m."),
                    "roof": {"type": ["string", "object", "boolean"], "description": "flat, gable, hip or none; or {kind, angle, overhang, parapet}. false: none."},
                    "roofAngle": {"type": "number", "description": "Degrees, for a sloped roof."},
                    "overhang": length("Roof overhang."),
                    "parapet": length("Height of the parapet of a flat roof."),
                    "window": {"type": "array", "items": point, "minItems": 2, "maxItems": 2, "description": "Only this part of the plan, in drawing units."},
                    "handles": {"type": "array", "items": {"type": "string"}, "description": "Only these objects of the plan."},
                    "plans": {"type": ["string", "array"], "description": "\"all\", or the numbers of the plans to build when the drawing has several."},
                    "layers": {"type": ["object", "array"], "description": "What layers hold, such as {\"A-WALL*\": \"wall\", \"A-FURN\": \"furniture\"}."},
                    "hiddenLayers": flag("Also read layers that are turned off."),
                    "furniture": flag("Furnish from the plan."),
                    "floors": flag("Make floors."),
                    "ceilings": flag("Make ceilings."),
                    "site": flag("Make the garden, paving and other outdoor things."),
                    "services": flag("Make pipes, ducts and cables."),
                    "lamps": flag("Make lamps."),
                    "sun": flag("Set the sun."),
                    "cameras": flag("Make a camera."),
                    "heightFromLevels": flag("Take wall heights from the levels written on the plan."),
                    "doorOpen": {"type": "number", "minimum": 0, "maximum": 1, "description": "How far doors stand open."},
                    "wallThickness": {"type": "array", "items": {"type": ["number", "string"]}, "minItems": 2, "maxItems": 2, "description": "[thinnest, thickest] wall to recognise."},
                    "centreLineThickness": length("Thickness of walls drawn as one line."),
                    "slabThickness": length("Thickness of floors."),
                    "maxGap": length("Largest gap in a wall that is closed."),
                    "metresPerUnit": {"type": "number", "minimum": 0, "description": "When the drawing's units are wrong."},
                    "openings": {"type": "object", "description": "Sill and head heights by kind, such as {\"window\": {\"sill\": 0.9, \"head\": 2.1}}."},
                    "materials": {"type": "object", "description": "Materials to use, such as {\"wall\": \"paint.white\", \"floors\": {\"kitchen\": \"tile.grey\"}}."}
                }),
                &[],
            ),
            false,
            true,
            true,
        ),
        tool(
            "model_apply",
            "Make or change the building",
            "Make or change a 3D building from one JSON document, in one undo step: levels, walls with doors and windows, rooms, \
             roof, stairs, furniture, services, lights, cameras, sun. Every entry has your own `id`; sending an id that exists \
             changes only the fields you send, `remove` deletes ids, and the same document twice changes nothing. Wrong entries \
             are left out and reported in `problems` with their path; `advice` names what looks wrong (blocked doors, furniture in \
             walls). Try dryRun: true first. Lengths are in `units` (m by default). Example: \
             {\"document\": {\"units\": \"m\", \"walls\": [{\"id\": \"south\", \"points\": [[0,0],[5,0]], \"windows\": [{\"id\": \"W1\", \"middle\": 2.5, \"width\": 2}]}], \
             \"furniture\": [{\"id\": \"sofa\", \"component\": \"sofa\", \"wall\": \"south\", \"along\": 1}]}}.",
            object(
                json!({
                    "document": {
                        "type": ["object", "string"],
                        "description": "The building document (model_help explains every field).",
                        "properties": {
                            "units": {"type": "string", "enum": ["m", "cm", "mm", "ft", "in", "drawing"]},
                            "levels": {"type": ["array", "object"]},
                            "materials": {"type": ["array", "object"]},
                            "walls": {"type": ["array", "object"]},
                            "doors": {"type": ["array", "object"]},
                            "windows": {"type": ["array", "object"]},
                            "openings": {"type": ["array", "object"]},
                            "rooms": {"type": ["array", "object"]},
                            "slabs": {"type": ["array", "object"]},
                            "roofs": {"type": ["array", "object"]},
                            "roof": {"type": "object"},
                            "stairs": {"type": ["array", "object"]},
                            "railings": {"type": ["array", "object"]},
                            "columns": {"type": ["array", "object"]},
                            "beams": {"type": ["array", "object"]},
                            "footings": {"type": ["array", "object"]},
                            "furniture": {"type": ["array", "object"]},
                            "services": {"type": ["array", "object"]},
                            "lights": {"type": ["array", "object"]},
                            "cameras": {"type": ["array", "object"]},
                            "sun": {"type": ["object", "boolean"]},
                            "site": {"type": "object"},
                            "render": {"type": "object"},
                            "objects": {"type": ["array", "object"]},
                            "remove": {"type": ["array", "string"]}
                        },
                        "examples": [{
                            "units": "m",
                            "walls": [
                                {"id": "south", "points": [[0, 0], [5, 0]], "windows": [{"id": "W1", "middle": 2.5, "width": 2}]},
                                {"id": "east", "points": [[5, 0], [5, 4]]},
                                {"id": "north", "points": [[5, 4], [0, 4]]},
                                {"id": "west", "points": [[0, 4], [0, 0]], "doors": [{"id": "D1", "middle": 0.8}]}
                            ],
                            "rooms": [{"id": "studio", "name": "Studio", "at": [2, 2], "floor": "floor.oak"}],
                            "roof": {"id": "roof", "kind": "flat"},
                            "furniture": [{"id": "sofa", "component": "sofa", "wall": "north", "along": 2.2}]
                        }]
                    },
                    "dryRun": flag("Only tell what would happen."),
                    "allOrNone": flag("Change nothing if any entry is wrong."),
                    "advice": {"type": ["boolean", "string"], "enum": [true, false, "all"], "description": "true (default): about what changed; \"all\": the whole model."}
                }),
                &["document"],
            ),
            false,
            true,
            true,
        ),
        tool(
            "model_read",
            "Read the building as a document",
            "The model in the drawing as the same JSON document model_apply takes, to look at or change. Ask for part of a large \
             model with `lists`, `level` or `handles`. Examples: {}; {\"lists\": [\"furniture\"]}; {\"units\": \"mm\", \"level\": \"Ground floor\"}.",
            object(
                json!({
                    "units": {"type": "string", "enum": ["m", "cm", "mm", "ft", "in", "drawing"]},
                    "lists": {"type": "array", "items": {"type": "string"}, "description": "Only these lists, such as walls, rooms, furniture."},
                    "level": {"type": "string", "description": "Only this level."},
                    "handles": {"type": "array", "items": {"type": "string"}, "description": "Only these objects."}
                }),
                &[],
            ),
            true,
            false,
            true,
        ),
        tool(
            "model_list",
            "List the 3D objects",
            "One line for each 3D object: handle, type, name, category, layer, position, size and material. Filter and page. \
             Positions and sizes are in drawing units. Doors \
             and windows are part of their wall: see model_read or model_schedule. Example: {\"category\": \"furniture\", \"limit\": 50}.",
            object(
                json!({
                    "category": {"type": "string", "description": "Such as wall, floor, ceiling, roof, furniture, lighting, vegetation."},
                    "layer": {"type": "string"},
                    "name": {"type": "string", "description": "Part of the name."},
                    "type": {"type": "string", "description": "Shape type, such as Wall or Component."},
                    "hidden": flag("Also objects that do not show."),
                    "limit": {"type": "integer", "minimum": 1, "maximum": MAX_ROWS, "description": "Default 100."},
                    "offset": {"type": "integer", "minimum": 0}
                }),
                &[],
            ),
            true,
            false,
            true,
        ),
        tool(
            "model_schedule",
            "Schedules of the model",
            "Tables of the model for checking and pricing: doors, windows, rooms (with areas), furniture, materials and services. \
             Example: {\"kind\": \"rooms\"}.",
            object(
                json!({
                    "kind": {"type": "string", "enum": ["doors", "windows", "rooms", "furniture", "materials", "services", "all"], "description": "Default all."},
                    "handles": {"type": "array", "items": {"type": "string"}}
                }),
                &[],
            ),
            true,
            false,
            true,
        ),
        tool(
            "model_render",
            "Look at the model",
            "Render a photographic picture of the model and return it as an image, so you can check your work. view: exterior, \
             interior (the largest roofed room), top (plan view from above; remove the roof or ceilings to see inside) or current; \
             or camera: a camera name, or {\"from\": [x,y,z], \"to\": [x,y,z], \"fov\": degrees} in drawing units. With neither, \
             the drawing's active camera. Default 960 x 540 with 48 samples (seconds to minutes); raise them for a final \
             picture. To save a picture to a file, use execute with command render3d and {\"view\": \"exterior\", \"path\": \"a.png\"}. \
             Examples: {\"view\": \"exterior\"}; {\"camera\": {\"from\": [0, -6000, 2000], \"to\": [2500, 2000, 1000]}, \"samples\": 24}.",
            object(
                json!({
                    "view": {"type": "string", "enum": ["exterior", "interior", "top", "current"]},
                    "camera": {
                        "type": ["string", "object"],
                        "properties": {"from": point, "to": point, "fov": {"type": "number", "minimum": 2, "maximum": 170}},
                        "required": ["from", "to"],
                        "additionalProperties": false
                    },
                    "width": {"type": "integer", "minimum": 16, "maximum": IMAGE_SIDE},
                    "height": {"type": "integer", "minimum": 16, "maximum": IMAGE_SIDE},
                    "samples": {"type": "integer", "minimum": 1, "maximum": 4096}
                }),
                &[],
            ),
            true,
            false,
            true,
        ),
        tool(
            "model_export",
            "Export the 3D model",
            "Export the model: glb (one file with materials, lights and cameras), blender (a GLB and a Python script that sets up \
             sun, camera and render), obj or stl. With `path` the files are saved (the others beside the first) and existing ones \
             are replaced; without it they come back in the answer (up to 4 MB). Save the drawing itself with `save`. \
             Examples: {\"format\": \"blender\", \"path\": \"/home/me/house/house.glb\"}; {\"format\": \"glb\"}.",
            object(
                json!({
                    "format": {"type": "string", "enum": ["glb", "blender", "obj", "stl"], "description": "Default from the path, else glb."},
                    "path": {"type": "string", "description": "File to write; its folder must exist."},
                    "handles": {"type": "array", "items": {"type": "string"}, "description": "Only these objects."},
                    "textures": flag("Bake the material patterns into images."),
                    "textureSize": {"type": "integer", "minimum": 16, "maximum": 2048, "description": "Pixels of a baked pattern; default 512 to a path, 128 in the answer."},
                    "sun": flag("Include the sun (glb)."),
                    "ground": flag("Include a ground plane (glb)."),
                    "planObjects": flag("Include 2D objects with thickness."),
                    "unit": {"type": "string", "enum": ["mm", "cm", "m", "in", "ft"], "description": "Unit of an obj or stl file."},
                    "up": {"type": "string", "enum": ["y", "z"], "description": "Up axis of an obj file."},
                    "tolerance": {"type": "number", "minimum": 0, "description": "Largest distance of triangles from curves, metres."}
                }),
                &[],
            ),
            false,
            true,
            true,
        ),
        tool(
            "model_views",
            "Draw plans and elevations from the model",
            "Draw 2D plans, elevations, sections or an axonometric view of the model as ordinary lines beside it (layers 3D-View*), \
             replacing the same view drawn before. Example: {\"views\": \"all\"}; {\"views\": \"section\", \"line\": [[0, 2000], [6000, 2000]]}; \
             {\"sheet\": \"House\", \"scale\": 50}. Lengths in drawing units.",
            object(
                json!({
                    "views": {"type": ["string", "array"], "description": "plan, ceiling, north, south, east, west, elevations, section, axonometric, all."},
                    "level": {"type": "string", "description": "Level of the plan, or all."},
                    "cut": {"type": "number", "description": "Height of the plan cut above the floor."},
                    "line": {"type": "array", "items": point, "minItems": 2, "maxItems": 2, "description": "Where a section cuts."},
                    "side": point,
                    "name": {"type": "string", "description": "Name of the section."},
                    "from": {"type": "string", "enum": ["southeast", "southwest", "northeast", "northwest"]},
                    "depth": {"type": "number", "minimum": 0},
                    "hidden": flag("Draw lines behind things too."),
                    "fill": flag("Fill what is cut."),
                    "without": {"type": "array", "items": {"type": "string"}, "description": "Categories to leave out."},
                    "at": point,
                    "sheet": {"type": ["boolean", "string"], "description": "Also on a layout sheet."},
                    "scale": {"type": "number", "minimum": 1},
                    "keep": flag("Do not replace the same view drawn before.")
                }),
                &[],
            ),
            false,
            true,
            true,
        ),
    ]
}

/// Whether `name` is one of the 3D tools.
pub fn is_model_tool(name: &str) -> bool {
    definitions().iter().any(|t| t["name"] == name)
}

/// Run a 3D tool. Bad arguments and failures are tool errors that say which field is wrong.
pub fn call(b: &mut dyn Backend, name: &str, args: &Value) -> Value {
    let args = match args {
        Value::Null => json!({}),
        a => a.clone(),
    };
    let input = definitions().into_iter().find(|t| t["name"] == name).map(|t| t["inputSchema"].clone()).unwrap_or_default();
    if let Err(e) = schema::check(&args, &input) {
        return error(&format!("Invalid arguments of {name}: {e}"));
    }
    let args = without_nulls(args);
    let r = match name {
        "model_help" => help(b, args),
        "model_from_plan" => from_plan(b, args),
        "model_apply" => apply(b, args),
        "model_read" => read(b, args),
        "model_list" => list(b, args),
        "model_schedule" => schedule(b, args),
        "model_render" => picture(b, args),
        "model_export" => export(b, args),
        "model_views" => views(b, args),
        other => Err(format!("unknown tool `{other}`")),
    };
    r.unwrap_or_else(|e| error(&e))
}

fn without_nulls(v: Value) -> Value {
    match v {
        Value::Object(o) => Value::Object(o.into_iter().filter(|(_, v)| !v.is_null()).collect()),
        v => v,
    }
}

fn error(message: &str) -> Value {
    json!({"content": [{"type": "text", "text": message}], "isError": true})
}

/// A readable answer and the whole result beside it.
fn answer(text: String, data: Value) -> Value {
    json!({"content": [{"type": "text", "text": trim_text(text)}], "structuredContent": data})
}

fn trim_text(text: String) -> String {
    match text.char_indices().nth(MAX_TEXT) {
        Some((at, _)) => {
            let head = text.get(..at).unwrap_or_default();
            format!("{head}\n... (cut: the rest is in structuredContent; ask for a smaller part)")
        }
        None => text,
    }
}

fn execute(b: &mut dyn Backend, command: &str, params: Value) -> Result<Value, String> {
    b.call("engine.execute", json!({"command": command, "params": params}))
}

fn words(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.as_f64().map_or_else(|| n.to_string(), number),
        Value::Array(a) => a.iter().map(words).collect::<Vec<_>>().join(", "),
        Value::Object(o) => o.iter().filter(|(_, v)| !v.is_null()).map(|(k, v)| format!("{k} {}", words(v))).collect::<Vec<_>>().join(", "),
        v => v.to_string(),
    }
}

/// At most three decimals.
fn number(x: f64) -> String {
    let t = format!("{x:.3}");
    let t = t.trim_end_matches('0').trim_end_matches('.');
    if t == "-0" { "0".into() } else { t.to_string() }
}

fn field<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn items<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default()
}

/// A titled list of lines, at most `MAX_LINES` of them.
fn section(out: &mut String, title: &str, list: &[Value], line: impl Fn(&Value) -> String) {
    if list.is_empty() {
        return;
    }
    out.push_str(&format!("\n{title} ({}):", list.len()));
    for v in list.iter().take(MAX_LINES) {
        out.push_str("\n- ");
        out.push_str(&line(v));
    }
    if let Some(more) = list.len().checked_sub(MAX_LINES).filter(|m| *m > 0) {
        out.push_str(&format!("\n- ... and {more} more"));
    }
}

/// Cut a list of `data` to `MAX_ROWS` entries and say so.
fn trim_list(data: &mut Value, key: &str, limit: usize) {
    let mut left = 0;
    if let Some(a) = data.get_mut(key).and_then(Value::as_array_mut)
        && a.len() > limit
    {
        left = a.len() - limit;
        a.truncate(limit);
    }
    if left > 0
        && let Some(o) = data.as_object_mut()
    {
        o.insert(format!("{key}Trimmed"), json!(format!("{left} more entries left out")));
    }
}

fn note(v: &Value) -> String {
    let at = ["path", "id", "handle"].iter().map(|k| field(v, k)).find(|t| !t.is_empty()).unwrap_or_default();
    let mut t = if at.is_empty() { field(v, "message").to_string() } else { format!("{at}: {}", field(v, "message")) };
    let s = field(v, "suggestion");
    if !s.is_empty() {
        t.push_str(" -> ");
        t.push_str(s);
    }
    t
}

fn help(b: &mut dyn Backend, mut args: Value) -> Result<Value, String> {
    if field(&args, "topic") == "components" {
        let search = field(&args, "search").to_string();
        let mut data = execute(b, "model3d.components", json!({"search": search}))?;
        let found = items(&data, "components");
        let mut text = format!("{} components (sizes [width, depth, height] in drawing units):", found.len());
        for c in found.iter().take(MAX_ROWS) {
            text.push_str(&format!("\n{} - {} [{}]", field(c, "id"), field(c, "name"), words(&c["size"])));
        }
        if found.is_empty() {
            text.push_str("\nNothing matches: try one word, or no search for the whole library.");
        }
        trim_list(&mut data, "components", MAX_ROWS);
        return Ok(answer(text, data));
    }
    if args.get("search").is_some() {
        return Err("Invalid arguments of model_help: `search` is used with topic components.".into());
    }
    if args.get("example").is_some()
        && args.get("topic").is_none()
        && let Some(o) = args.as_object_mut()
    {
        o.insert("topic".into(), json!("examples"));
    }
    let data = execute(b, "model3d.help", args)?;
    let mut text = items(&data, "text").iter().filter_map(Value::as_str).collect::<Vec<_>>().join("\n");
    let mut rest = data.clone();
    if let Some(o) = rest.as_object_mut() {
        o.remove("text");
        o.remove("topic");
    }
    if rest.as_object().is_some_and(|o| !o.is_empty()) {
        text.push('\n');
        text.push_str(&rest.to_string());
    }
    // Text only: a schema is long, and sending it twice helps nobody.
    Ok(json!({"content": [{"type": "text", "text": trim_text(text)}]}))
}

fn from_plan(b: &mut dyn Backend, mut args: Value) -> Result<Value, String> {
    let mut take = |k: &str| args.as_object_mut().and_then(|o| o.remove(k));
    if take("update").is_some_and(|v| v == true) {
        take("keep");
        let follow = match take("follow") {
            None => None,
            Some(v) => Some(v.as_bool().ok_or("`follow` must be true or false")?),
        };
        return update(b, args, follow);
    }
    take("restore");
    let mut data = execute(b, "model3d.fromplan", args)?;
    let mut text = field(&data, "message").to_string();
    if let Some(c) = data.get("counts").filter(|c| c.as_object().is_some_and(|o| !o.is_empty())) {
        text.push_str(&format!("\nFound: {}.", words(c)));
    }
    let sentence = |v: &Value| v.as_str().map_or_else(|| words(v), str::to_string);
    section(&mut text, "Rooms", items(&data, "rooms"), sentence);
    section(&mut text, "Assumptions", items(&data, "assumptions"), sentence);
    section(&mut text, "Warnings", items(&data, "warnings"), sentence);
    section(&mut text, "Doubtful", items(&data, "doubtful"), |v| {
        format!("{} {}: {} -> {}", field(v, "handle"), field(v, "name"), field(v, "doubt"), field(v, "suggestion"))
    });
    section(&mut text, "Left out of the plan", items(&data, "leftOut"), |v| {
        format!("{} {}: {} -> {}", field(v, "handle"), field(v, "what"), field(v, "reason"), field(v, "suggestion"))
    });
    for key in ["rooms", "doubtful", "leftOut", "handles"] {
        trim_list(&mut data, key, MAX_ROWS);
    }
    Ok(answer(text, data))
}

/// The model follows what changed in the plan.
fn update(b: &mut dyn Backend, args: Value, follow: Option<bool>) -> Result<Value, String> {
    let preview = args.get("preview").is_some_and(|v| *v == true);
    let mut data = execute(b, "model3d.update", args)?;
    if let Some(on) = follow.filter(|_| !preview) {
        let set = execute(b, "model3d.follow", json!({ "on": on }))?;
        if let (Some(o), Some(f)) = (data.as_object_mut(), set.get("follow")) {
            o.insert("follow".into(), f.clone());
        }
    }
    let mut text = field(&data, "message").to_string();
    section(&mut text, "Changed with the plan", items(&data, "changes"), |v| {
        let what = v.get("what").filter(|w| w.as_array().is_some_and(|a| !a.is_empty())).map_or_else(String::new, |w| format!(": {}", words(w)));
        format!("{} {} {}{what}", field(v, "change"), field(v, "handle"), field(v, "name"))
    });
    section(&mut text, "To look at", items(&data, "conflicts"), |v| {
        format!("{} {} -> {}", field(v, "handle"), field(v, "message"), field(v, "suggestion"))
    });
    section(&mut text, "Warnings", items(&data, "warnings"), |v| v.as_str().map_or_else(|| words(v), str::to_string));
    for key in ["changes", "conflicts"] {
        trim_list(&mut data, key, MAX_ROWS);
    }
    Ok(answer(text, data))
}

fn apply(b: &mut dyn Backend, args: Value) -> Result<Value, String> {
    let mut data = execute(b, "model3d.apply", args)?;
    let mut text = field(&data, "message").to_string();
    section(&mut text, "Problems (not done)", items(&data, "problems"), note);
    section(&mut text, "Advice (done, but looks wrong)", items(&data, "advice"), note);
    section(&mut text, "Notes", items(&data, "notes"), note);
    if let Some(ids) = data.get("ids").and_then(Value::as_object).filter(|o| !o.is_empty()) {
        let list: Vec<String> = ids.iter().take(100).map(|(id, h)| if h.is_null() { id.clone() } else { format!("{id}={}", words(h)) }).collect();
        let more = ids.len().saturating_sub(list.len());
        let more = if more > 0 { format!(" ... and {more} more") } else { String::new() };
        text.push_str(&format!("\nIds: {}{more}", list.join("; ")));
    }
    if let Some(ids) = data.get_mut("ids").and_then(Value::as_object_mut)
        && ids.len() > MAX_ROWS
    {
        let first: Map<String, Value> = std::mem::take(ids).into_iter().take(MAX_ROWS).collect();
        *ids = first;
        if let Some(o) = data.as_object_mut() {
            o.insert("idsTrimmed".into(), json!("only the first ids are listed; model_read gives all"));
        }
    }
    trim_list(&mut data, "advice", 100);
    Ok(answer(text, data))
}

fn read(b: &mut dyn Backend, args: Value) -> Result<Value, String> {
    let data = execute(b, "model3d.read", args)?;
    let document = data.get("document").cloned().unwrap_or_default();
    let body = document.to_string();
    let mut text = field(&data, "message").to_string();
    section(&mut text, "Not written as entries (they stay in the drawing)", items(&data, "skipped"), |v| {
        format!("{} {}: {}", field(v, "id"), field(v, "name"), field(v, "reason"))
    });
    if body.len() > MAX_TEXT {
        let counts: Vec<String> =
            document.as_object().into_iter().flatten().filter_map(|(k, v)| v.as_array().map(|a| format!("{k}: {}", a.len()))).collect();
        let text = format!(
            "{text}\nThe document is too large to send whole ({} characters). Ask for part of it with `lists`, `level` or `handles`. It has {}.",
            body.len(),
            counts.join(", ")
        );
        return Ok(answer(text, json!({"tooLarge": true, "characters": body.len(), "counts": counts, "objects": data["objects"]})));
    }
    text.push('\n');
    text.push_str(&body);
    Ok(answer(text, data))
}

fn list(b: &mut dyn Backend, mut args: Value) -> Result<Value, String> {
    let take = |args: &mut Value, key: &str| args.as_object_mut().and_then(|o| o.remove(key)).and_then(|v| v.as_f64());
    let limit = take(&mut args, "limit").map_or(100, |v| v as usize).clamp(1, MAX_ROWS);
    let offset = take(&mut args, "offset").map_or(0, |v| v.min(100_000.0) as usize);
    if let Some(o) = args.as_object_mut() {
        o.insert("limit".into(), json!(offset.saturating_add(limit).min(100_000)));
    }
    let data = execute(b, "model3d.list", args)?;
    let count = data.get("count").and_then(Value::as_u64).unwrap_or(0);
    let page: Vec<Value> = items(&data, "objects").iter().skip(offset).take(limit).cloned().collect();
    let mut text = format!("{count} 3D objects; {} shown from {offset}.", page.len());
    for v in &page {
        text.push_str(&format!(
            "\n{} {} \"{}\" [{}] layer {} at {} size {} {}",
            field(v, "handle"),
            field(v, "type"),
            field(v, "name"),
            field(v, "category"),
            field(v, "layer"),
            words(&v["at"]),
            words(&v["size"]),
            field(v, "material")
        ));
    }
    if (offset.saturating_add(page.len()) as u64) < count {
        text.push_str(&format!("\nMore: ask with offset {}.", offset.saturating_add(page.len())));
    }
    Ok(answer(text, json!({"count": count, "offset": offset, "returned": page.len(), "objects": page})))
}

fn schedule(b: &mut dyn Backend, args: Value) -> Result<Value, String> {
    let mut data = execute(b, "model3d.schedule", args)?;
    let mut text = field(&data, "message").to_string();
    let mut schedules = items(&data, "schedules").to_vec();
    for s in &mut schedules {
        text.push_str(&format!("\n\n{}\n{}", field(s, "title"), items(s, "columns").iter().map(words).collect::<Vec<_>>().join(" | ")));
        let rows = items(s, "rows");
        for r in rows.iter().take(100) {
            let cells: Vec<String> = r.as_array().map_or_else(|| vec![words(r)], |a| a.iter().map(words).collect());
            text.push('\n');
            text.push_str(&cells.join(" | "));
        }
        if rows.len() > 100 {
            text.push_str(&format!("\n... and {} more rows", rows.len() - 100));
        }
        trim_list(s, "rows", MAX_ROWS);
    }
    // The single schedule is repeated at the top by the engine: keep one copy.
    if let Some(o) = data.as_object_mut() {
        o.remove("columns");
        o.remove("rows");
        o.remove("tables");
        o.insert("schedules".into(), Value::Array(schedules));
    }
    Ok(answer(text, data))
}

fn picture(b: &mut dyn Backend, mut args: Value) -> Result<Value, String> {
    if let Some(o) = args.as_object_mut() {
        if !o.contains_key("width") && !o.contains_key("height") {
            o.insert("width".into(), json!(960));
            o.insert("height".into(), json!(540));
        }
        o.entry("samples").or_insert(json!(48));
        let side = |k: &str| o.get(k).and_then(Value::as_u64);
        if let (Some(w), Some(h)) = (side("width"), side("height"))
            && w.saturating_mul(h) > IMAGE_PIXELS
        {
            return Err(format!(
                "Invalid arguments of model_render: width x height is {w} x {h}; a picture returned here has at most {IMAGE_PIXELS} pixels."
            ));
        }
    }
    render::take_report();
    let data = execute(b, "render3d", args)?;
    let png = data.get("data").and_then(Value::as_str).ok_or("the renderer returned no picture")?;
    let size = format!("{} x {} pixels", data["width"], data["height"]);
    let text = match render::take_report() {
        Some(r) => format!("Camera \"{}\", {size}, {} samples, {:.1} s.", r.camera, r.samples, r.seconds),
        None => format!("Picture of {size}."),
    };
    Ok(json!({"content": [{"type": "image", "data": png, "mimeType": "image/png"}, {"type": "text", "text": text}]}))
}

fn mime(name: &str) -> &'static str {
    match name.rsplit_once('.').map(|(_, e)| e) {
        Some("glb") => "model/gltf-binary",
        Some("obj") => "model/obj",
        Some("mtl") => "model/mtl",
        Some("stl") => "model/stl",
        Some("py") => "text/x-python",
        Some("png") => "image/png",
        _ => "application/octet-stream",
    }
}

fn export(b: &mut dyn Backend, mut args: Value) -> Result<Value, String> {
    let inline = args.get("path").and_then(Value::as_str).is_none_or(|p| p.trim().is_empty());
    // Files that travel in the answer keep their material patterns small.
    if inline && let Some(o) = args.as_object_mut() {
        o.entry("textureSize").or_insert(json!(128));
    }
    let mut data = execute(b, "export3d", args)?;
    let mut text = field(&data, "message").to_string();
    section(&mut text, "Left out", items(&data, "problems"), note);
    let mut resources = Vec::new();
    if inline {
        let total: u64 = items(&data, "files").iter().filter_map(|f| f["bytes"].as_u64()).sum();
        if total > MAX_INLINE_BYTES {
            return Err(format!("The export is {total} bytes, too large to return here (at most {MAX_INLINE_BYTES}): give a `path` to save it."));
        }
        if let Some(files) = data.get_mut("files").and_then(Value::as_array_mut) {
            for f in files {
                let blob = f.as_object_mut().and_then(|o| o.remove("data"));
                let name = field(f, "name").to_string();
                if let Some(blob) = blob {
                    let uri = format!("bidcad://export/{}", name.replace(' ', "%20"));
                    resources.push(json!({"type": "resource", "resource": {"uri": uri, "mimeType": mime(&name), "blob": blob}}));
                }
            }
        }
    }
    for f in items(&data, "files") {
        let at = if field(f, "path").is_empty() { field(f, "name") } else { field(f, "path") };
        text.push_str(&format!("\n{at} ({} bytes)", f["bytes"]));
    }
    let mut out = answer(text, data);
    if let Some(c) = out.get_mut("content").and_then(Value::as_array_mut) {
        c.extend(resources);
    }
    Ok(out)
}

fn views(b: &mut dyn Backend, args: Value) -> Result<Value, String> {
    let data = execute(b, "model3d.views", args)?;
    let mut text = field(&data, "message").to_string();
    section(&mut text, "Drawings", items(&data, "views"), |v| {
        format!(
            "{}: {} objects at {}",
            field(v, "title"),
            v["objects"].as_array().map_or_else(|| v["objects"].to_string(), |a| a.len().to_string()),
            words(&v["at"])
        )
    });
    section(&mut text, "Problems", items(&data, "problems"), |v| v.as_str().map_or_else(|| note(v), str::to_string));
    Ok(answer(text, data))
}
