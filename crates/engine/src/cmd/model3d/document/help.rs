//! `model3d.help`: what a program needs to know to write a building document, by topic.

use serde_json::{Map, Value, json};

use super::super::measure::closest;
use super::super::{catalogue, per_metre};
use super::fields::{self, F, Kind};
use crate::cmd::{CommandSpec, bad};
use crate::{Result, Session};

const CMD: &str = "model3d.help";

/// Whole documents that work, with what they show.
pub const EXAMPLES: [(&str, &str, &str); 3] = [
    ("room", "One room with a door, a window, a roof and furniture.", include_str!("examples/room.json")),
    ("change", "Changes to that room: only what changes is sent, by its id.", include_str!("examples/change.json")),
    ("house", "A house of two storeys with stairs, kitchen, bathroom, bedrooms and cameras.", include_str!("examples/house.json")),
];

/// Shapes of the entries of `objects`.
pub fn shapes() -> Value {
    serde_json::from_str(include_str!("examples/shapes.json")).unwrap_or(Value::Null)
}

const TOPICS: [&str; 16] = [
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
];

const OVERVIEW: &[&str] = &[
    "One JSON document describes a building or a change to one. model3d.apply {\"document\": ...} makes it in one step that one undo takes back; model3d.read gives the document of what is in the drawing.",
    "Coordinates: x to the right and y up on the sheet (north, unless `site.north` says otherwise), heights up. Lengths are numbers in `units` (m, cm, mm, ft, in), or texts with their own unit, such as \"250 mm\". Angles are degrees counter-clockwise from +x.",
    "Heights are over the floor of the `level` of the entry. An entry without a level is on the one nearest to zero.",
    "Give every entry an `id` of your own. Sending an entry with an id that exists changes that object: only the fields you send change, and null puts a field back to its default. What you do not mention stays. `remove` is a list of ids.",
    "Leave out what you do not care about: thicknesses, heights, materials and sizes have usual values. Walls reach the next level, ceilings hang under it, roofs sit on the walls.",
    "The answer has `ok`, `ids` (your id and the handle of the object), `problems` (what was not done: {path, message, suggestion}) and `advice` (what was done but looks wrong: a door that is blocked, a chair that faces away). Correct the entries they name and send only those again.",
    "Send {\"dryRun\": true} to only hear what would happen, and {\"allOrNone\": true} to change nothing when anything is wrong.",
    "Order of work: levels, walls with their doors and windows, rooms, stairs, roof, furniture, lights, cameras. A document can have all of them, or one at a time.",
    "Next: model3d.help {\"topic\": \"examples\"} for whole documents, {\"topic\": \"document\", \"schema\": true} for the JSON schema, or a list by its name. A 2D floor plan in the drawing becomes a model with model3d.fromPlan and follows its changes with model3d.update; pictures come from render3d and drawings from model3d.views.",
];

fn notes(topic: &str) -> &'static [&'static str] {
    match topic {
        "overview" => OVERVIEW,
        "document" => &[
            "The top of a document may have the fields listed here; all are optional. A list with a single entry may be written as that entry.",
            "`objects` takes whole definitions, for what no other list can say: {\"id\", \"name\", \"category\", \"shape\": {\"type\", ...}, \"at\": [x, y, z], \"rotation\", \"material\"}. Lengths are in the units of the document, `at` is an absolute height, and angles inside `shape` are radians.",
        ],
        "walls" => &[
            "A wall runs along its points. Its doors, windows and openings are listed in it, or at the top of the document with `wall` or a point `at`.",
            "Walls of a room should end at the same points: rooms are found where walls join all round. Separate walls are easier to work with than one closed wall, because furniture is placed along them.",
            "A wall under a sloping roof is cut by it; {\"info\": {\"roofCut\": \"no\"}} keeps it whole.",
            "Change the height of a storey in `levels`; a wall keeps the height it was made with until you send `height`.",
        ],
        "openings" => &[
            "Doors, windows and openings go in a wall, by `middle` or `offset` (distance along it from its first point) or by a point `at`.",
            "Usual sizes and sills are filled in by `kind`. `hinge` is the edge of the wall path with the hinges, `swing` the side the door opens to, looking along the wall; `toward` says both with a point.",
            "To move a door, send its wall and id with a new `middle`, or use opening.edit {\"wall\": handle, \"index\": 0, \"by\": 300} (drawing units along the wall, `up` for its height). To delete one, put its id in `remove`.",
        ],
        "rooms" => &[
            "A point `at` inside the walls makes the floor and the ceiling of the room, whatever its form. With an `outline` no walls are needed.",
            "A stair that climbs into the room gets its hole by itself when the stair is in the drawing or in the same document.",
            "To turn the boards or tiles of a slab or a wall, give it {\"info\": {\"patternAngle\": \"45\"}} (degrees).",
            "Rooms do not follow walls that move later: send the room again with `at`.",
        ],
        "roofs" => &[
            "A roof covers the outside of the walls of its `level`, or of the building at the point `over`, or an `outline`. It sits on top of the walls; the triangles under a gable are closed by themselves.",
        ],
        "stairs" => &[
            "`at` is the left end of the first step for somebody about to climb, and `facing` the way it climbs. The height reaches the next level by itself; about 0.18 m for each step.",
            "A straight stair of 17 steps is about 4.8 m long and needs a free landing at its end. An L turns to the right and a U comes back on its right.",
        ],
        "furniture" => &[
            "By how much instead of where to: 3dmove {\"handles\": [...], \"by\": [x, y, z]}, 3drotate {\"handles\", \"angle\": degrees, \"at\": [x, y, z]}, 3dscale {\"handles\": [one], \"side\": \"+x\", \"length\"} for one side of it. Lengths are in drawing units. {\"along\": true} takes along what stands on it.",
            "Say where: `wall` with `along` (its back against the wall), `center` or `at` (middle of its back) with `facing`, `around` a table with `count`, or `on` another piece.",
            "`facing` is where its front looks. Pieces near a wall turn their back to it by themselves.",
            "When a wall has rooms on both sides, say which with `room` or `side`. Lamps that hang go up to the ceiling by themselves, and things that go on a counter to its height.",
            "`params` are the options of a component, listed below with their usual values; a choice takes its word or its number: {\"component\": \"person.walking\", \"params\": {\"step\": \"passing\", \"build\": \"slim\", \"hair\": \"long\", \"coat\": 1, \"bag\": \"backpack\", \"mirror\": 1}}. `parts` gives a part another material: {\"jumper\": \"fabric.green\"}; people have jumper, trousers, shoes, hair, skin, coat, bag, straps, cap.",
            "Vary step, build, hair, coat, bag, mirror and colours, and no two people of a crowd look the same. person.sitting has the place of its chair: `on` any seat (with `at` to say where on a bench), or `around` a table with the `count` and `gap` of its chairs.",
            "Streets: car, car.taxi, car.van and bus.city take {\"lights\": 1}; signal.traffic and signal.pedestrian take `light`; lamp.street.tall, hydrant, flagpole, food.cart, bench.street, kiosk, barrier and bollard. A barrier or a fence is as long as its `width`.",
            "model3d.components {\"search\": \"chair\"} lists the library with usual sizes; {\"group\": \"street\"} or {\"group\": \"people\"} what belongs together.",
        ],
        "buildings" => &[
            "A whole building in one entry, for streets and cities: {\"buildings\": [{\"id\": \"corner\", \"outline\": [[0, 0], [24, 0], [24, 18], [0, 18]], \"floors\": 12, \"lit\": 0.3, \"material\": \"brick\"}]}. It is one object of some fifteen parts, however many windows it has: use it for what is seen from outside, and `walls` with `rooms` for a building one goes into.",
            "`front` is windows (a masonry front with a cornice), ribbon (bands of glass), curtain (a glass tower with a grid of bars) or grid (deep piers and beams). {\"id\": \"tower\", \"outline\": [...], \"height\": 146, \"front\": \"curtain\", \"lit\": 0.4} is a glass tower of 146 m.",
            "`tiers` for one that steps back: [{\"floors\": 6}, {\"height\": 80, \"inset\": 4, \"front\": \"curtain\"}]. A tier may have its own `outline` instead of an `inset`.",
            "A third number of a point bends the side that follows: [[0, 0], [20, 0, 0.414], [28, 8], ...] is a round corner. Outlines may be concave; windows are fitted to every front, and an inset never crosses itself.",
            "The ground floor has shops with boards in two colours and `awnings` (share of the shops); `ground` same or blind makes others. `bands` is tiers, floors or none. `blind` has a point near every front without windows, such as one against a neighbour: it also makes the building lighter.",
            "`lit` 0.3 lights three windows in ten: whole storeys of offices, single rooms of flats and hotels, most of them dim; `seed` says which, and changes the colours of the shops. Give every building another seed.",
            "Behind every window, lit or dark, one looks into a room with furniture, lamps, blinds and curtains that moves as one walks past, at no cost in triangles: offices behind curtain and ribbon fronts, flats behind windows, offices or a hotel behind a grid, shops below. {\"parts\": {\"glass\": \"window.dark.bronze\"}} tints the glass (.grey, .bronze, .blue, .green, or window.mirror); a glass of your own keeps the rooms with \"like\": \"window.dark\".",
            "Over the shops hang signs with words such as CAFE or BOOKS, letters of light or boxes with white letters; {\"names\": \"MOSS AND LAMP | PHARMACY\"} gives the first of them names of your own. `age` (0 to 1) is how lived in a building with separate windows is: 0.4 puts air conditioners in some windows, from 0.5 on houses of up to 9 storeys have fire escapes.",
            "`parts` recolours wall, glass, lit, lit.cool, lit.dim, frames, shops, fascia, signs, signs.2, letters, awnings, awnings.2, bands, parapet, roof, plant, tanks, coolers, escapes and lit.shops: {\"wall\": \"brick\", \"bands\": \"concrete\"}.",
            "Far behind, \"simple\": true draws a building with a fraction of the triangles.",
        ],
        "texts" => &[
            "Letters in space, as deep as you say: {\"texts\": [{\"id\": \"sign\", \"text\": \"THEATRE\", \"wall\": \"south\", \"along\": 6, \"above\": 4.5, \"height\": 0.9, \"depth\": 0.15, \"bold\": true}]}. `wall` sets them on the outside of that wall, and round it where it is round; `side` or `room` choose the other side.",
            "Without a wall `at` is the foot of the last line, at the back of the letters, and `facing` the side they are read from; `radius` bends the line round a front, and -8 sets it on the inside of a round room of 8 m.",
            "`parts` gives the `front` and the `sides` of the letters their own materials: {\"front\": \"sign glow\", \"sides\": \"metal.black\"}. Letters that shine have a material with `emission` and `emissionStrength`.",
            "A text of a drawing in the plan is another thing: this one is a solid, and is exported as such.",
        ],
        "services" => &[
            "Pipes, ducts and cables follow their points; heights are over the floor of the level. `kind` and `system` belong together: pipe with coldWater, hotWater, drainage, vent or gas; duct with supplyAir, returnAir or exhaustAir; cable with electrical or data.",
        ],
        "lights" => &[
            "A light with `component` is a lamp people see (lamp.pendant, lamp.ceiling, lamp.floor, lamp.wall ...). Without it, it is only light: point, spot, area or sun.",
            "`power` is watts of light: 10 to 30 for a room lamp. The sun of the whole scene is `sun` at the top of the document.",
        ],
        "cameras" => &[
            "`from` is the eye and `to` what it looks at. Without heights the eye is 1.6 m over the floor and looks level. Lens 18 to 24 for rooms, 28 to 35 for houses.",
            "render3d takes pictures from the active camera, or from any with {\"camera\": id}.",
        ],
        "materials" => &[
            "Use the names of the library anywhere a material goes. `materials` in a document makes new ones or changes them: start from another with `like` and change what differs.",
            "Fields: name, like, color, color2, roughness, metallic, opacity, transmission, ior, clearcoat, emission, emissionStrength, pattern, patternSize (metres), bump; sheen (velvet), anisotropy (-1 to 1, brushed metal), thin (light through leaves, curtains, lamp shades), coatRoughness, iridescence; layers.",
            "`layers` make a surface look alive: up to 6, from the bottom up, each {\"kind\", \"amount\"} and what differs from the usual of its kind; `layers` below lists them all with their ranges. A layer with `speed` moves in the view and in videos.",
            "`mask` keeps a layer to a part: {\"by\": \"ground\", \"from\": 1, \"to\": 0} is all of it at the ground and none a metre above. `from` above `to` turns it round.",
            "The quickest way is words: {\"name\": \"garden wall\", \"describe\": \"old wet brick with moss\"} in `materials`, or material.describe to see what it gives. Then change single layers with material.layer.set.",
        ],
        "pictures" => &[
            "Photographs, posters, screens, signs and paintings on surfaces. `pictures` in a document brings them into the drawing: [{\"name\": \"poster\", \"path\": \"poster.png\"}], or with the bytes of the file in base64 as `data`. PNG, JPEG and WebP; picture.add does one, picture.list and picture.delete the rest.",
            "Each brings a material of the same name that shows it, and fills with it the whole surface it is given to. `glow` makes it shine: 3 for a screen, 8 for an advertisement in daylight, 0.2 to 0.5 in the evening, when more turns it pale; left out it is a print.",
            "Give that material to a part of anything: {\"id\": \"board\", \"component\": \"picture\", \"wall\": \"w1\", \"along\": 2, \"above\": 1.2, \"width\": 1.5, \"height\": 1, \"material\": \"poster\"} in `furniture` is a board with a frame ({\"params\": {\"frame\": 0}}: none); {\"parts\": {\"screen\": \"advert\"}} is a television that shows it. The surface decides the proportions: give it those of the picture (`shownAs` of picture.list).",
            "For a picture somewhere on a larger surface, or over and over, write the layer yourself in `materials`: {\"name\": \"mural\", \"like\": \"brick\", \"layers\": [{\"kind\": \"picture\", \"picture\": \"poster\", \"size\": [2, 3], \"at\": [1, 0.5]}]}. `size` in metres ([width, height], or the width), `at` its lower left corner on the surface, `turn` in degrees, `repeat`: true for wallpaper, `amount` below 1 lets the wall through. On a wall x runs along it and y is the height.",
            "The file of the drawing keeps each picture once, whoever shows it: at most 64 pictures, 8 MB each and 32 MB together. They are shown with at most 1024 pixels along a side.",
        ],
        "examples" => &["Whole documents that work as they are. Send one to model3d.apply in an empty drawing, look at it, and change it."],
        _ => &[],
    }
}

fn kinds(topic: &str) -> Vec<&'static Kind> {
    match topic {
        "walls" => vec![&fields::WALLS, &fields::FOOTINGS],
        "openings" => vec![&fields::DOORS, &fields::WINDOWS, &fields::OPENINGS],
        "rooms" => vec![&fields::ROOMS, &fields::SLABS],
        "roofs" => vec![&fields::ROOFS],
        "stairs" => vec![&fields::STAIRS, &fields::RAILINGS],
        "furniture" => vec![&fields::FURNITURE],
        "buildings" => vec![&fields::BUILDINGS],
        "texts" => vec![&fields::TEXTS],
        "services" => vec![&fields::SERVICES],
        "lights" => vec![&fields::LIGHTS, &fields::SUN],
        "cameras" => vec![&fields::CAMERAS, &fields::RENDER],
        "document" => {
            let mut v = vec![&fields::LEVELS];
            v.extend(fields::KINDS);
            v.extend([&fields::SUN, &fields::SITE, &fields::RENDER]);
            v
        }
        _ => Vec::new(),
    }
}

fn form(f: F) -> String {
    match f {
        F::Text => "text".into(),
        F::Material => "name of a material".into(),
        F::Color => "colour: a name or \"#rrggbb\"".into(),
        F::Flag => "true or false".into(),
        F::Num => "number".into(),
        F::Angle => "degrees".into(),
        F::Count(max) => format!("whole number, 1 to {max}"),
        F::Len => "length".into(),
        F::Size => "length above zero".into(),
        F::Point => "[x, y]".into(),
        F::Point3 => "[x, y] or [x, y, height over the floor]".into(),
        F::Facing => "degrees, \"north\" | \"south\" | \"east\" | \"west\", or a point [x, y] to face".into(),
        F::Vertices => "[[x, y], ...]".into(),
        F::Points3 => "[[x, y, height], ...]".into(),
        F::Holes => "list of outlines or ids of stairs".into(),
        F::Choice(l) => l.join(" | "),
        F::Texts => "{name: text}".into(),
        F::Shares => "number or [numbers]".into(),
        F::Numbers => "{name: number}".into(),
        F::List(k) => format!("list of {}", k.list),
        F::Part(_) => "name of a material, false, or an object".into(),
        F::Grade => format!("object of numbers: {}", super::super::grade::names()),
    }
}

fn described(k: &Kind, whole: bool) -> Value {
    let mut fields = Map::new();
    for f in k.fields.iter() {
        let mut t = format!("{}. {}", form(f.form), f.about);
        if let F::Part(p) = f.form {
            t += &format!(" ({})", p.fields.iter().map(|f| f.key).collect::<Vec<_>>().join(", "));
        }
        fields.insert(f.key.into(), json!(t));
    }
    let mut v = json!({ "list": k.list, "about": k.about, "fields": fields });
    if let Some(o) = v.as_object_mut() {
        if k.common {
            o.insert(
                "alsoHas".into(),
                if whole {
                    fields::COMMON.iter().map(|f| (f.key.to_string(), json!(format!("{}. {}", form(f.form), f.about)))).collect::<Map<_, _>>().into()
                } else {
                    json!(fields::COMMON.iter().map(|f| f.key).collect::<Vec<_>>())
                },
            );
        }
        if !matches!(k.list, "sun" | "site" | "render") {
            o.insert("example".into(), fields::sample(k));
        }
    }
    v
}

/// The JSON schema of the whole document.
pub fn document_schema() -> Value {
    let mut p = Map::new();
    p.insert(
        "units".into(),
        json!({ "enum": ["m", "cm", "mm", "ft", "in", "drawing"], "description": "Unit of every length; metres when left out" }),
    );
    let list = |k: &Kind| json!({ "type": "array", "items": fields::schema(k) });
    p.insert("levels".into(), list(&fields::LEVELS));
    p.insert(
        "pictures".into(),
        json!({ "type": "array", "items": { "type": "object", "properties": { "name": { "type": "string" }, "path": { "type": "string", "description": "A PNG, JPEG or WebP file" }, "data": { "type": "string", "description": "Or its bytes in base64" }, "glow": { "type": "number", "description": "How strongly it shines; left out: a print" }, "material": { "type": "boolean", "description": "false: no material that shows it" } } } }),
    );
    p.insert(
        "materials".into(),
        json!({ "type": "array", "items": { "type": "object", "required": ["name"], "properties": { "name": { "type": "string" }, "like": { "type": "string", "description": "Start from this material" }, "color": { "type": ["string", "array"] }, "layers": { "type": "array", "maxItems": 6, "items": { "type": "object", "required": ["kind"], "properties": { "kind": { "type": "string" }, "amount": { "type": "number" }, "scale": { "type": "number" } } } }, "describe": { "type": "string", "description": "Words instead of fields" } } } }),
    );
    for k in fields::KINDS {
        p.insert(k.list.into(), list(k));
    }
    p.insert("roof".into(), fields::schema(&fields::ROOFS));
    for k in [&fields::SUN, &fields::SITE, &fields::RENDER] {
        p.insert(k.list.into(), fields::schema(k));
    }
    p.insert("objects".into(), json!({ "type": "array", "description": "Whole definitions, for what no other list can say", "items": { "type": "object", "required": ["shape"] } }));
    p.insert(
        "remove".into(),
        json!({ "type": "array", "items": { "type": "string" }, "description": "Ids of what goes: objects, rooms, groups, doors and windows" }),
    );
    json!({ "$schema": "https://json-schema.org/draft/2020-12/schema", "title": "Building document", "type": "object", "properties": p, "additionalProperties": false })
}

fn help(s: &mut Session, p: &Value) -> Result<Value> {
    if let Some(k) = p.as_object().and_then(|o| o.keys().find(|k| !["topic", "schema", "example"].contains(&k.as_str()))) {
        return Err(bad(CMD, format!("There is no option `{k}`: use topic, schema, example.")));
    }
    let asked = match p.get("topic") {
        None | Some(Value::Null) => if p.get("example").is_some() { "examples" } else { "overview" }.to_string(),
        Some(Value::String(t)) => t.trim().to_ascii_lowercase(),
        Some(_) => return Err(bad(CMD, format!("`topic` must be one of: {}", TOPICS.join(", ")))),
    };
    let topic = match asked.as_str() {
        "roof" => "roofs",
        "doors" | "windows" | "door" | "window" | "opening" => "openings",
        "sun" => "lights",
        "render" => "cameras",
        "posters" | "poster" | "screens" | "screen" | "images" | "image" | "paintings" | "textures" => "pictures",
        "slabs" => "rooms",
        "letters" | "signs" | "sign" => "texts",
        "building" | "towers" | "tower" | "facades" | "fronts" | "city" => "buildings",
        t => TOPICS.iter().copied().find(|x| *x == t || x.trim_end_matches('s') == t).unwrap_or(""),
    };
    if topic.is_empty() {
        let near = closest(&asked, TOPICS).map(|n| format!(" Did you mean \"{n}\"?")).unwrap_or_default();
        return Err(bad(CMD, format!("There is no topic \"{asked}\".{near} `topic` must be one of: {}", TOPICS.join(", "))));
    }
    let schema = super::super::flag(CMD, p, "schema", false)?;
    let mut o = Map::new();
    o.insert("topic".into(), json!(topic));
    o.insert("text".into(), json!(notes(topic)));
    match topic {
        "overview" => {
            o.insert("topics".into(), json!(TOPICS));
            o.insert("example".into(), example("room"));
        }
        "examples" => {
            let one = p.get("example").and_then(Value::as_str);
            let list = EXAMPLES.iter().filter(|(n, ..)| one.is_none_or(|x| x.eq_ignore_ascii_case(n)));
            let list: Vec<Value> = list.map(|(n, about, _)| json!({ "name": n, "about": about, "document": example(n) })).collect();
            if list.is_empty() {
                return Err(bad(CMD, format!("`example` must be one of: {}", EXAMPLES.map(|e| e.0).join(", "))));
            }
            o.insert("examples".into(), json!(list));
        }
        "materials" => {
            let names: Vec<&str> = catalogue::library_materials().iter().map(|m| m.name.as_str()).collect();
            o.insert("library".into(), json!(names));
            o.insert(
                "inThisDrawing".into(),
                json!(s.doc().map(|d| d.materials3d.iter().map(|m| m.name.clone()).collect::<Vec<_>>()).unwrap_or_default()),
            );
            o.insert("layers".into(), super::super::material_layers::kinds());
            o.insert(
                "example".into(),
                json!({ "materials": [
                    { "name": "wall sage", "like": "paint.white", "color": "#b9c4ae" },
                    { "name": "garden wall", "like": "brick", "layers": [
                        { "kind": "rainStreaks", "amount": 0.5 },
                        { "kind": "moss", "amount": 0.5, "mask": { "by": "ground", "from": 1.5, "to": 0 } },
                        { "kind": "wet", "amount": 0.6 }
                    ] },
                    { "name": "courtyard", "describe": "paving with puddles and some moss" }
                ] }),
            );
        }
        "pictures" => {
            o.insert(
                "inThisDrawing".into(),
                json!(s.doc().map(|d| d.pictures3d.iter().map(|m| m.name.clone()).collect::<Vec<_>>()).unwrap_or_default()),
            );
            o.insert(
                "example".into(),
                json!({
                    "pictures": [{ "name": "poster", "path": "poster.png" }, { "name": "advert", "path": "advert.jpg", "glow": 3 }],
                    "furniture": [
                        { "id": "board", "component": "picture", "at": [2, 0], "facing": "south", "above": 1.2, "width": 1.5, "height": 1, "material": "poster" },
                        { "id": "tv", "component": "tv.unit", "at": [5, 0], "facing": "south", "parts": { "screen": "advert" } }
                    ]
                }),
            );
        }
        "document" => {
            let mut top = Map::new();
            for (k, t) in [
                ("units", "Unit of every length: m, cm, mm, ft or in; metres when left out"),
                ("pictures", "Picture files for posters, screens and paintings: see the topic pictures"),
                ("materials", "New materials and changes to them: see the topic materials"),
                ("roof", "One roof, instead of the list `roofs`"),
                ("objects", "Whole definitions, for what no other list can say"),
                ("remove", "Ids of what goes: objects, rooms, groups, doors and windows"),
            ] {
                top.insert(k.into(), json!(t));
            }
            top.extend(kinds(topic).iter().map(|k| (k.list.to_string(), json!(k.about))));
            o.insert("fields".into(), Value::Object(top));
            o.insert(
                "everyEntry".into(),
                fields::COMMON.iter().map(|f| (f.key.to_string(), json!(format!("{}. {}", form(f.form), f.about)))).collect::<Map<_, _>>().into(),
            );
            o.insert("shapes".into(), shapes());
        }
        _ => {
            o.insert("lists".into(), kinds(topic).iter().map(|k| described(k, true)).collect());
        }
    }
    if topic == "furniture" {
        let u = per_metre(s);
        let list: Map<String, Value> = bidcad_scene::components::catalogue()
            .iter()
            .map(|c| {
                let z = catalogue::component_size(c.id, &catalogue::complete_params(c.id, &std::collections::BTreeMap::new(), u));
                let m = |v: f64| super::super::measure::round(v / u, 2);
                let more: Vec<String> = c
                    .params
                    .iter()
                    .filter(|(n, _)| !matches!(*n, "w" | "d" | "h"))
                    .map(|(n, v)| {
                        let words: Vec<String> = c.choices(n).iter().enumerate().map(|(i, w)| format!("{i} {w}")).collect();
                        match words.len() {
                            0 => format!("{n} {v}"),
                            2 => format!("{n} {v} (0 or 1)"),
                            _ => format!("{n} {v} ({})", words.join(", ")),
                        }
                    })
                    .collect();
                let mut more = if more.is_empty() { String::new() } else { format!("; params: {}", more.join(", ")) };
                let opens = catalogue::opens(c, &std::collections::BTreeMap::new());
                if !opens.is_empty() {
                    more += &format!("; opens: {}", opens.join(", "));
                }
                (c.id.to_string(), json!(format!("{}: {} x {} x {} m{more}", c.name, m(z.x), m(z.y), m(z.z))))
            })
            .collect();
        o.insert("components".into(), Value::Object(list));
    }
    if schema {
        o.insert(
            "schema".into(),
            match topic {
                "document" | "overview" | "examples" | "materials" | "pictures" => document_schema(),
                t => kinds(t).iter().map(|k| (k.list.to_string(), fields::schema(k))).collect::<Map<_, _>>().into(),
            },
        );
    }
    Ok(Value::Object(o))
}

pub fn example(name: &str) -> Value {
    EXAMPLES.iter().find(|(n, ..)| *n == name).and_then(|(.., t)| serde_json::from_str(t).ok()).unwrap_or(Value::Null)
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(CMD, "Help for Building Documents", help)
            .params(
                "{topic?: overview|document|walls|openings|rooms|roofs|stairs|furniture|buildings|texts|services|lights|cameras|materials|pictures|examples, schema? (true: with the JSON schema), example?: room|change|house} \u{2192} {topic, text: [sentences], lists?: [{list, about, fields, example}], example?, examples?, schema?}",
            )
            .enabled(|_| Ok(()))
            .noundo(),
    ]
}
