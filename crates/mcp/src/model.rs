//! The 3D building tools: a few orthogonal tools over the engine's building commands, with
//! strict argument schemas, short readable answers, results as structured content, and large
//! results paged or trimmed with a note.

use bidcad_engine::cmd::VideoQuality;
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
/// Most corrections of one call.
const MAX_CORRECTIONS: usize = 200;
/// Most bytes of files returned inside an answer instead of saved to a path.
const MAX_INLINE_BYTES: u64 = 4 << 20;
/// Largest side and most pixels of a picture returned to the caller.
const IMAGE_SIDE: u64 = 2048;
const IMAGE_PIXELS: u64 = 2048 * 1152;

/// Seconds a call waits for a video before it tells how far it is.
const VIDEO_WAIT: u32 = 20;

const STOREY_ACTIONS: [&str; 9] = ["list", "propose", "accept", "set", "add", "remove", "reorder", "repeat", "align"];

const HELP_TOPICS: [&str; 17] = [
    "overview",
    "document",
    "walls",
    "openings",
    "rooms",
    "roofs",
    "stairs",
    "furniture",
    "buildings",
    "texts",
    "services",
    "lights",
    "cameras",
    "materials",
    "pictures",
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
    let storey = |about: &str| json!({"type": ["integer", "string"], "description": about});
    let answers = json!({
        "type": "object",
        "description": "Answers to the questions about the storeys, by their id: the `answer` of one of the options, a value of your own, or {\"option\": n}. Such as {\"height:1\": 3.2, \"used:3\": false}."
    });
    let quality = VideoQuality::ALL.map(|q| format!("{}: {}; without {}.", q.name(), q.about(), q.without())).join(" ");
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
             it, running again replaces what it made before, unless keep is true. For a building of several floors read the \
             storeys with model_storeys first: with open questions nothing is made until they get `answers` or `accept`. Read \
             `findings` (model_check corrects them), `warnings`, `doubtful` and `leftOut`, then look with model_render and \
             correct with model_apply. Examples: {\"preview\": true}; {\"roof\": \"gable\", \"wallHeight\": 2.7}; \
             {\"answers\": {\"height:1\": 3.2}, \"accept\": true}; {\"update\": true}.",
            object(
                json!({
                    "preview": flag("Only report what would be made."),
                    "keep": flag("Do not replace what an earlier run made."),
                    "update": flag("Carry the changes of the plan over to the model that was made from it, with the settings it was made with."),
                    "restore": flag("With update: also bring back what was erased from the model by hand."),
                    "follow": flag("Keep the model up to date by itself from here on, whenever the plan changes."),
                    "answers": answers,
                    "accept": flag("Take what is proposed for the questions about the storeys that are not answered."),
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
            "model_storeys",
            "Storeys of the building",
            "Which plan of the sheet is which storey, how high each one is and what stands over what. Every value says who stated it, how \
             sure it is and why; what the plan does not say is a question with its options. A value that is set or accepted is \
             never guessed again. Actions: list; propose (read the plans and keep their storeys; fresh forgets what was decided); accept \
             (with answers, the proposed answer for the other questions); set; add; remove; reorder; repeat (one plan, N equal \
             storeys); align (by a point of each plan, or match). After a change of a building that was made already, send \
             model_from_plan with update. Examples: {}; {\"action\": \"accept\", \"answers\": {\"height:1\": 3.2}}; \
             {\"action\": \"set\", \"storey\": \"GROUND FLOOR\", \"height\": 3.4}; {\"action\": \"repeat\", \"storey\": 2, \"times\": 5}; \
             {\"action\": \"align\", \"storey\": 2, \"match\": true}; {\"action\": \"reorder\", \"storeys\": [2, 1, 3]}.",
            object(
                json!({
                    "action": {"type": "string", "enum": STOREY_ACTIONS, "description": "Default list."},
                    "units": {"type": "string", "enum": ["m", "cm", "mm", "ft", "in", "drawing"], "description": "Unit of floors and heights; default m."},
                    "answers": answers,
                    "accept": flag("propose: take what is proposed for the questions that are not answered."),
                    "questions": {"type": "array", "items": {"type": "string"}, "description": "accept: only these questions."},
                    "everything": flag("accept: all values stay as they are now, also those that were clear."),
                    "fresh": flag("propose: forget what was decided."),
                    "options": {"type": "object", "description": "propose: any option of model_from_plan about reading the plan, such as {\"plans\": [0, 2]}."},
                    "storey": storey("The storey, by its number or its name."),
                    "name": {"type": "string", "description": "set, add: what it is called."},
                    "used": flag("set: whether the model has it."),
                    "floor": length("set, add: level of its finished floor."),
                    "height": length("set, add: from its floor to the next one."),
                    "repeat": {"type": "integer", "minimum": 1, "maximum": 200, "description": "set, add: how many equal storeys its plan stands for."},
                    "times": {"type": "integer", "minimum": 1, "maximum": 200, "description": "repeat: how many equal storeys its plan stands for."},
                    "area": {"type": "array", "items": point, "minItems": 2, "maxItems": 2, "description": "set, add: two corners around its plan, in drawing units."},
                    "align": {"type": "object", "description": "set: {here: [x, y], there: [x, y]}, a point of its plan and the point of the plan below it stands over."},
                    "parts": {"type": "array", "items": {"type": "object"}, "description": "set: rooms with a floor level of their own: [{floor, rooms: [name or [x, y]]}]."},
                    "reset": {"type": ["string", "array"], "description": "set: \"all\", or the values to read from the plan again."},
                    "above": storey("add, reorder: put it over this storey."),
                    "below": storey("add, reorder: put it under this storey."),
                    "storeys": {"type": "array", "items": {"type": ["integer", "string"]}, "description": "reorder: all of the model from the bottom up."},
                    "ground": storey("reorder: the one on the ground."),
                    "here": {"description": "align: a point of its plan.", "type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 3},
                    "there": {"description": "align: the same point in the plan of the storey below.", "type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 3},
                    "match": flag("align: lay the walls of both plans over each other.")
                }),
                &[],
            ),
            false,
            false,
            true,
        ),
        tool(
            "model_check",
            "Check the building",
            "What is wrong with the building: walls and columns with nothing under them, storeys that do not line up, stairs that end \
             short or have no opening or headroom, floors and roofs with gaps or in each other, heights that contradict the levels on \
             the plan, openings above their wall, two plans in one storey, shafts and pipes that end, faces of two objects in one place that look different. Each finding has its place, a \
             reason, and `command` when a command corrects it. correct runs those commands and looks again; dismiss keeps one from being \
             told again, with a reason, until what it comes from changes. These checks do not replace the structural calculation of an \
             engineer. Examples: {}; {\"correct\": \"all\"}; {\"correct\": [\"unsupported:2F\"]}; \
             {\"dismiss\": \"unsupported:2F\", \"reason\": \"it hangs from the roof\"}; {\"restore\": \"all\"}.",
            object(
                json!({
                    "correct": {"type": ["string", "array"], "items": {"type": "string"}, "description": "\"all\", or the ids of the findings to correct."},
                    "dismiss": {"type": "string", "description": "Id of a finding."},
                    "reason": {"type": "string", "description": "Why it is dismissed."},
                    "restore": {"type": "string", "description": "Id of a dismissed finding, or \"all\"."}
                }),
                &[],
            ),
            false,
            false,
            true,
        ),
        tool(
            "model_apply",
            "Make or change the building",
            "Make or change a 3D building from one JSON document, in one undo step: levels, walls with doors and windows, rooms, \
             roof, stairs, furniture, pictures (posters, screens), whole buildings by rule, letters, services, lights, cameras, sun. Every entry has your own `id`; sending an id that exists \
             changes only the fields you send, `remove` deletes ids, and the same document twice changes nothing. Wrong entries \
             are left out and reported in `problems` with their path; `advice` names what looks wrong (blocked doors, furniture in \
             walls). Try dryRun: true first. To move, turn or size what is there by an amount, the commands 3dmove, 3drotate and 3dscale (model_help, topic furniture) are shorter. Lengths are in `units` (m by default). Example: \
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
                            "pictures": {"type": ["array", "object"]},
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
                            "buildings": {"type": ["array", "object"]},
                            "texts": {"type": ["array", "object"]},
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
             picture. grade, look and automatic change this picture only; to keep them in the drawing use execute with \
             render.grade or render.look. To save a picture to a file, use execute with command render3d and {\"view\": \"exterior\", \"path\": \"a.png\"}. \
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
                    "samples": {"type": "integer", "minimum": 1, "maximum": 4096},
                    "grade": {"type": ["string", "object"], "description": "Light and colour of the finished picture over those of the drawing: words (\"warmer, a little more contrast\") or numbers ({\"contrast\": 10, \"temperature\": 8})."},
                    "look": {"type": "string", "description": "A ready-made look of the picture, not of a material: natural, real estate bright, warm evening, blue hour... (render.look lists them), or none."},
                    "automatic": flag("Measure exposure and white from the picture."),
                    "time": {"type": "number", "minimum": 0, "maximum": 86400, "description": "Seconds: water, rain and signs that move are where they are then."}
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
            "model_video",
            "Make a video",
            "Make an MP4 video of a camera tour of the model and save it to `path`. First make the tour with execute: \
             model3d.tour.flight (one take that flows, as a drone films: from outside through the house and out again), model3d.tour.build (the plan \
             is drawn with light, the model builds itself, then a flight that ends with the whole building), model3d.tour.film (a film of the building with cuts from shot to shot), model3d.tour.rooms (one walk through the \
             rooms), model3d.tour.orbit (once around it) or model3d.tour.new (your own stops). quality: draft (720p, plain \
             colours, seconds: to see the way of the camera), fast (default: 1080p with colours, materials and shadows: for \
             most videos) or high (all that the 3D view shows). {\"estimate\": true} instead of `path` says how long each \
             takes on this computer, from a few images really made, and what it leaves out: ask it when the person wonders which \
             to take. The call comes back after `wait` seconds at most, with \
             the video ready or with its job number, the images done and the seconds left: ask again with {\"job\": 1} until \
             state is done. {\"job\": 1, \"stop\": true} ends it and leaves no file. One video is made at a time; meanwhile \
             the other tools work and what they change is not in it. Tell the person what `without` says the quality leaves out. \
             Examples: {\"path\": \"/home/me/house.mp4\"}; {\"tour\": \"Evening\", \"path\": \"/home/me/evening.mp4\", \
             \"quality\": \"high\", \"size\": \"4k\", \"fps\": 60}; {\"path\": \"/home/me/phone.mp4\", \"shape\": \"9:16\", \
             \"quality\": \"draft\"}; {\"tour\": \"Evening\", \"estimate\": true}; {\"job\": 1}.",
            object(
                json!({
                    "tour": {"type": "string", "description": "Name of the tour; needed when the drawing has several."},
                    "path": {"type": "string", "description": "The .mp4 file to write; its folder must exist, an old file is replaced."},
                    "quality": {"type": "string", "enum": VideoQuality::ALL.map(VideoQuality::name), "description": quality},
                    "size": {"type": "string", "enum": ["720p", "1080p", "1440p", "2160p", "4k"], "description": "Shorter side of the images. Default 1080p, a draft 720p."},
                    "shape": {"type": "string", "enum": ["16:9", "9:16", "1:1", "4:3", "3:4", "4:5", "21:9"], "description": "Default 16:9; 9:16 for phones."},
                    "fps": {"type": "integer", "enum": [24, 30, 60], "description": "Images a second; default 30."},
                    "from": {"type": "number", "minimum": 0, "description": "Only from this second of the tour."},
                    "to": {"type": "number", "minimum": 0, "description": "Only to this second of the tour."},
                    "estimate": flag("Only say how long a video takes here, in `quality` or in each of them; no file is made."),
                    "job": {"type": "integer", "minimum": 1, "description": "Ask for a video that was started; the last one with {}."},
                    "stop": flag("End the video of `job`, or the last one."),
                    "wait": {"type": "number", "minimum": 0, "maximum": 50, "description": "Seconds to wait for it; default 20."}
                }),
                &[],
            ),
            false,
            true,
            false,
        ),
        tool(
            "model_video_preview",
            "Look at a tour before its video",
            "Look at a camera tour in seconds before you make its video: one picture with three small images of every shot, each \
             with its number, name and time, and the faults of each shot: the camera goes through something, looks at a bare wall, \
             has something right before it, sees only sky, goes or turns too fast. Shots with faults have red captions, and every \
             fault says how to correct it. Look at the picture yourself: is each shot what the person asked for? Correct the \
             tour, look again at the shots you changed, then call model_video. Examples: {}; {\"tour\": \"Evening\"}; \
             {\"tour\": \"Evening\", \"shots\": [2, 5]}.",
            object(
                json!({
                    "tour": {"type": "string", "description": "Name of the tour; needed when the drawing has several."},
                    "shots": {"type": "array", "items": {"type": "integer", "minimum": 1}, "description": "Only these shots, by number; default all."},
                    "quality": {"type": "string", "enum": ["draft", "fast", "high"], "description": "As in model_video; default fast."},
                    "shape": {"type": "string", "enum": ["16:9", "9:16", "1:1", "4:3", "3:4", "4:5", "21:9"], "description": "As in model_video; default 16:9. An upright video shows the middle of what a lying one shows."}
                }),
                &[],
            ),
            true,
            false,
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
        "model_storeys" => storeys(b, args),
        "model_check" => check(b, args),
        "model_apply" => apply(b, args),
        "model_read" => read(b, args),
        "model_list" => list(b, args),
        "model_schedule" => schedule(b, args),
        "model_render" => picture(b, args),
        "model_export" => export(b, args),
        "model_views" => views(b, args),
        "model_video" => video(b, args),
        "model_video_preview" => video_preview(b, args),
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
    section(&mut text, "Questions", items(&data, "questions"), question);
    section(&mut text, "Findings", items(&data, "findings"), finding);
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

/// `model3d.storeys.set {"storey":1,"height":3.2}`: ready to send with `execute`.
fn command(v: &Value) -> Option<String> {
    let c = v.get("command").filter(|c| c.is_object())?;
    let mut p = c.get("params").map(Value::to_string).unwrap_or_default();
    if let Some((at, _)) = p.char_indices().nth(400) {
        p.truncate(at);
        p.push_str(" ... (whole in structuredContent)");
    }
    Some(format!("{} {p}", field(c, "id")))
}

/// A question about the storeys with its options.
pub fn question(v: &Value) -> String {
    let mut t = format!("[{}] {} Why it is asked: {}.", field(v, "id"), field(v, "text"), field(v, "why").trim_end_matches('.'));
    for o in items(v, "options") {
        let own = o.get("proposed").is_some_and(|p| *p == true);
        let answer = o.get("answer").map(Value::to_string).unwrap_or_default();
        t.push_str(&format!("\n    {}{}: {answer}", field(o, "text"), if own { " (proposed)" } else { "" }));
    }
    t
}

/// A finding of the checks with the command that corrects it.
pub fn finding(v: &Value) -> String {
    let mut t = format!("[{}] {}: {} -> {}", field(v, "id"), field(v, "severity"), field(v, "message"), field(v, "suggestion"));
    if let Some(c) = command(v) {
        t.push_str(&format!("\n    corrected by: {c}"));
    }
    // What only somebody who knows the plan can say: the command that takes the answer.
    if let Some(a) = v.get("answers").filter(|a| a.is_object()) {
        let is = items(a, "is").iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ");
        let params = a.get("params").map(Value::to_string).unwrap_or_default();
        t.push_str(&format!("\n    answered by: {} {} with `is`, likely one of: {is}", field(a, "id"), trim_text(params)));
    }
    t
}

/// A storey in a line: "2 LEVEL 2: floor 3, height 3.2 (decided)".
pub fn storey(v: &Value) -> String {
    let id = v.get("id").map(words).unwrap_or_default();
    if v.get("used").is_some_and(|u| *u == false) {
        let why = v.pointer("/stated/used/why").and_then(Value::as_str).unwrap_or_default();
        return format!("{id} {}: not used ({why})", field(v, "name"));
    }
    let said = |k: &str| {
        let s = v.pointer(&format!("/stated/{k}")).unwrap_or(&Value::Null);
        match field(s, "by") {
            "plan" => {
                format!("{}, {} % sure", field(s, "why"), words(&json!((s.get("sure").and_then(Value::as_f64).unwrap_or(0.0) * 100.0).round())))
            }
            by => by.to_string(),
        }
    };
    let value = |k: &str| v.get(k).map(words).unwrap_or_default();
    let mut t = format!("{id} {}: floor {} ({}), height {} ({})", field(v, "name"), value("floor"), said("floor"), value("height"), said("height"));
    if v.get("repeat").and_then(Value::as_u64).is_some_and(|n| n > 1) {
        t.push_str(&format!(", {} equal storeys ({})", value("repeat"), said("repeat")));
    }
    for p in items(v, "parts") {
        let names = p.get("names").map(words).unwrap_or_default();
        t.push_str(&format!(", floor {} in {}", p.get("floor").map(words).unwrap_or_default(), if names.is_empty() { "a part" } else { &names }));
    }
    t
}

fn storeys(b: &mut dyn Backend, mut args: Value) -> Result<Value, String> {
    let mut take = |k: &str| args.as_object_mut().and_then(|o| o.remove(k));
    let action = take("action").and_then(|a| a.as_str().map(str::to_string)).unwrap_or_else(|| "list".into());
    if let Some(Value::Object(more)) = take("options") {
        if action != "propose" {
            return Err("`options` is only for the action propose".into());
        }
        if let Some(o) = args.as_object_mut() {
            o.extend(more);
        }
    }
    let id = if action == "list" { "model3d.storeys".to_string() } else { format!("model3d.storeys.{action}") };
    let mut data = execute(b, &id, args)?;
    let mut text = field(&data, "message").to_string();
    section(&mut text, &format!("Storeys, in {}", field(&data, "units")), items(&data, "storeys"), storey);
    section(&mut text, "Questions", items(&data, "questions"), question);
    trim_list(&mut data, "storeys", MAX_ROWS);
    Ok(answer(text, data))
}

/// Run the commands that correct findings, one at a time, and look again after each one: a
/// correction can settle others or leave the model behind its storeys. `only`: the ids to correct;
/// `None`: all that have a command. The answer: what was run, and the check after it.
pub fn correct(run: &mut dyn FnMut(&str, Value) -> Result<Value, String>, only: Option<&[String]>) -> Result<(Vec<Value>, Value), String> {
    let mut done: Vec<Value> = Vec::new();
    let mut tried = std::collections::BTreeSet::new();
    loop {
        let now = run("model3d.check", json!({}))?;
        let behind = |f: &Value| field(f, "kind") == "outdated";
        let mut next = items(&now, "findings").iter().filter(|f| {
            let asked = only.is_none_or(|l| l.iter().any(|x| x == field(f, "id"))) || (behind(f) && !done.is_empty());
            asked && command(f).is_some_and(|c| behind(f) || !tried.contains(&format!("{} {c}", field(f, "id"))))
        });
        // Faces in one plane are moved apart all at once: each move is right whatever the others do, and
        // in a large scene there are hundreds.
        let moves = |f: &Value| field(f, "kind") == "same-place" && f.pointer("/command/id").is_some_and(|c| c == "3dmove");
        let Some(first) = next.next().filter(|_| done.len() < MAX_CORRECTIONS) else { return Ok((done, now)) };
        let rest: Vec<&Value> = if moves(first) { next.filter(|f| moves(f)).collect() } else { Vec::new() };
        for f in std::iter::once(first).chain(rest) {
            tried.insert(format!("{} {}", field(f, "id"), command(f).unwrap_or_default()));
            let (id, params) = (f.pointer("/command/id").and_then(Value::as_str).unwrap_or_default(), f.pointer("/command/params").cloned());
            let r = run(id, params.unwrap_or_else(|| json!({})));
            let failed = r.is_err();
            let error = r.err();
            done.push(json!({ "finding": field(f, "id"), "message": field(f, "message"), "command": f.get("command"), "error": error }));
            if failed && behind(f) {
                // Without it every other correction would be of an old model.
                return Ok((done, now));
            }
        }
    }
}

fn check(b: &mut dyn Backend, mut args: Value) -> Result<Value, String> {
    let mut take = |k: &str| args.as_object_mut().and_then(|o| o.remove(k));
    let (fix, dismiss, reason, restore) = (take("correct"), take("dismiss"), take("reason"), take("restore"));
    if [fix.is_some(), dismiss.is_some(), restore.is_some()].iter().filter(|x| **x).count() > 1 {
        return Err("Give one of `correct`, `dismiss` and `restore` at a time.".into());
    }
    let mut done = Vec::new();
    let mut data = match (fix, dismiss, restore) {
        (Some(which), ..) => {
            let ids: Option<Vec<String>> = match &which {
                Value::String(t) if t.eq_ignore_ascii_case("all") => None,
                Value::String(t) => Some(vec![t.clone()]),
                v => Some(v.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_string)).collect()),
            };
            let (d, now) = correct(&mut |id, p| execute(b, id, p), ids.as_deref())?;
            done = d;
            now
        }
        (_, Some(f), _) => execute(b, "model3d.check.dismiss", json!({ "finding": f, "reason": reason }))?,
        (_, _, Some(f)) => execute(b, "model3d.check.restore", json!({ "finding": f }))?,
        _ => execute(b, "model3d.check", json!({}))?,
    };
    let mut text = field(&data, "message").to_string();
    section(&mut text, "Corrected", &done, |v| {
        let how = command(v).unwrap_or_default();
        let e = field(v, "error");
        if e.is_empty() { format!("[{}] {how}", field(v, "finding")) } else { format!("[{}] {how} was refused: {e}", field(v, "finding")) }
    });
    section(&mut text, "Findings", items(&data, "findings"), finding);
    section(&mut text, "Dismissed", items(&data, "dismissed"), |v| {
        format!("[{}] {} Reason: {}", field(v, "id"), field(v, "message"), field(v, "reason"))
    });
    let n = field(&data, "note");
    if !text.contains(n) {
        text.push_str(&format!("\n{n}"));
    }
    if let Some(o) = data.as_object_mut().filter(|_| !done.is_empty()) {
        o.insert("corrected".into(), json!(done));
    }
    trim_list(&mut data, "findings", MAX_ROWS);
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
    section(&mut text, "Questions", items(&data, "questions"), question);
    section(&mut text, "Findings", items(&data, "findings"), finding);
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
    let text = match data.get("grade") {
        Some(g) => format!("{text} Grade: {g}."),
        None => text,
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

fn video(b: &mut dyn Backend, mut args: Value) -> Result<Value, String> {
    if let Some(o) = args.as_object_mut() {
        o.entry("wait").or_insert(json!(VIDEO_WAIT));
    }
    let data = execute(b, "model3d.tour.video", args)?;
    let mut text = field(&data, "message").to_string();
    if data["state"] == "failed" {
        return Err(text);
    }
    section(&mut text, "Qualities", items(&data, "estimates"), |v| {
        format!("{}: about {} s; {}; left out: {}", field(v, "quality"), words(&v["seconds"]), field(v, "about"), field(v, "without"))
    });
    for (key, says) in [("drawnWith", "Drawn with"), ("writtenWith", "Written with"), ("without", "Left out in this quality")] {
        let v = field(&data, key);
        if !v.is_empty() {
            text.push_str(&format!("\n{says}: {v}."));
        }
    }
    Ok(answer(text, data))
}

fn video_preview(b: &mut dyn Backend, mut args: Value) -> Result<Value, String> {
    if let Some(o) = args.as_object_mut() {
        o.remove("path");
    }
    let mut data = execute(b, "model3d.tour.sheet", args)?;
    let picture = data.as_object_mut().and_then(|o| o.remove("data")).and_then(|v| v.as_str().map(str::to_string));
    let mut text = field(&data, "message").to_string();
    section(&mut text, "Shots", items(&data, "shots"), |v| {
        let name = field(v, "name");
        let named = if name.is_empty() { String::new() } else { format!(" {name}") };
        let mut line = format!("{}{named}: {} to {} s, stops {}", words(&v["shot"]), words(&v["from"]), words(&v["to"]), words(&v["stops"]));
        for f in items(v, "findings") {
            line.push_str(&format!("\n  - {} {}", field(f, "message"), field(f, "suggestion")));
        }
        line
    });
    let mut out = answer(text, data);
    if let (Some(c), Some(p)) = (out.get_mut("content").and_then(Value::as_array_mut), picture) {
        c.push(json!({"type": "image", "data": p, "mimeType": "image/png"}));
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
