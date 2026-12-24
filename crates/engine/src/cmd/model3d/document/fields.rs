//! The form of a building document: every list, every field, what it means and how it is written.
//! One table serves reading, checking, writing back, the JSON schema and the help.

use bidcad_scene::components::Component;
use serde_json::{Map, Value, json};

use super::super::measure::{Unit, closest, round};
use super::super::{catalogue, color_value};

/// What a field holds. Lengths, sizes and points are written in the unit of the document.
#[derive(Clone, Copy, Debug)]
pub enum F {
    Text,
    /// The name of a material.
    Material,
    Color,
    Flag,
    Num,
    /// Degrees.
    Angle,
    Count(u64),
    /// Any length, or a length above zero.
    Len,
    Size,
    Point,
    /// Its height is over the floor of the level.
    Point3,
    /// Degrees counter-clockwise from +X, a word (`"north"`: up on the sheet), or a point to face.
    Facing,
    /// `[x, y, bulge?]`.
    Vertices,
    Points3,
    /// Outlines, or ids of stairs.
    Holes,
    Choice(&'static [&'static str]),
    Texts,
    Numbers,
    /// A number, or a list of them.
    Shares,
    List(&'static Kind),
    /// `false`: none; a text: its material; an object: everything.
    Part(&'static Kind),
    /// What is done with the light of pictures: `{contrast: 10, look: "natural"}`.
    Grade,
}

#[derive(Debug)]
pub struct Field {
    pub key: &'static str,
    pub form: F,
    pub about: &'static str,
}

/// One kind of entry.
#[derive(Debug)]
pub struct Kind {
    /// Its list in the document.
    pub list: &'static str,
    pub one: &'static str,
    pub about: &'static str,
    pub fields: &'static [Field],
    /// Whether an entry is an object of its own, with the fields of [`COMMON`].
    pub common: bool,
}

const fn f(key: &'static str, form: F, about: &'static str) -> Field {
    Field { key, form, about }
}

/// Fields of every entry that makes an object.
pub const COMMON: &[Field] = &[
    f("id", F::Text, "A name of your own for it. Send the same id again to change it, or put it in `remove`"),
    f("name", F::Text, "The name people see"),
    f("level", F::Text, "The level it stands on, by name; left out: the level nearest to zero"),
    f("above", F::Len, "Height over the floor of its level"),
    f("material", F::Material, "Its material (model3d.materials lists them)"),
    f("parts", F::Texts, "Materials of its parts: {\"legs\": \"metal.black\"}"),
    f("layer", F::Text, "Its layer; left out: the layer of its category"),
    f("color", F::Color, "Its colour in the plan: a name or \"#rrggbb\"; left out: the colour of the layer"),
    f("category", F::Text, "What it is, for lists and layers; left out: what the kind of entry says"),
    f("info", F::Texts, "Free texts for schedules: {\"cost\": \"120\"}"),
];

pub const DOOR_KINDS: &[&str] = &[
    "door",
    "doubleDoor",
    "slidingDoor",
    "glassSlider",
    "garageDoor",
    "swingDoor",
    "wallSlidingDoor",
    "bypassDoor",
    "foldingDoor",
    "accordionDoor",
    "pivotDoor",
    "rollerDoor",
    "gate",
];
pub const WINDOW_KINDS: &[&str] =
    &["window", "slidingWindow", "awningWindow", "fixedWindow", "tiltTurnWindow", "hopperWindow", "hungWindow", "louvreWindow"];

macro_rules! opening {
    ($list:literal, $one:literal, $about:literal, $kinds:expr) => {
        Kind {
            list: $list,
            one: $one,
            about: $about,
            common: false,
            fields: &[
                f("id", F::Text, "Its mark in the schedule (\"D1\"); send it again to change it"),
                f("kind", F::Choice($kinds), "Which kind; the first is the usual one"),
                f("wall", F::Text, "Id of its wall; needed only outside a wall, and left out it goes to the wall nearest to `at`"),
                f("level", F::Text, "Its level, to find the wall nearest to `at`; left out: the level nearest to zero"),
                f("at", F::Point, "A point near the wall: its middle goes to the nearest place on the wall"),
                f("middle", F::Len, "Or: distance along the wall, from its first point to the middle of the opening"),
                f("offset", F::Len, "Or: distance along the wall, from its first point to the nearer edge of the opening"),
                f("width", F::Size, "Width"),
                f("height", F::Size, "Height"),
                f("sill", F::Len, "Height of its bottom over the foot of the wall"),
                f("hinge", F::Choice(&["start", "end"]), "The edge with the hinges, along the wall"),
                f("swing", F::Choice(&["left", "right"]), "The side it opens to, looking along the wall"),
                f("toward", F::Point, "Or: a point on the side it opens to, near its hinges"),
                f(
                    "open",
                    F::Shares,
                    "How far it stands open, 0 to 1 (to -1 the other way: swingDoor, tiltTurnWindow); a list has a number for each leaf",
                ),
                f("panels", F::Count(100), "Panes or leaves"),
            ],
        }
    };
}
pub static DOORS: Kind = opening!("doors", "door", "Doors, in a wall", DOOR_KINDS);
pub static WINDOWS: Kind = opening!("windows", "window", "Windows, in a wall", WINDOW_KINDS);
pub static OPENINGS: Kind = opening!("openings", "opening", "Openings without a door, in a wall", &["hole"]);

pub static WALLS: Kind = Kind {
    list: "walls",
    one: "wall",
    about: "Walls along their points, with their doors and windows",
    common: true,
    fields: &[
        f(
            "points",
            F::Vertices,
            "Its path: two points or more; a third number bends the stretch that follows (the tangent of a quarter of its angle)",
        ),
        f("close", F::Flag, "Join the last point to the first"),
        f("thickness", F::Size, "Thickness; 0.15 m when left out"),
        f("height", F::Size, "Height; up to the next level when left out"),
        f("side", F::Choice(&["center", "left", "right"]), "Where the points run in its thickness, looking along them"),
        f("doors", F::List(&DOORS), "Its doors"),
        f("windows", F::List(&WINDOWS), "Its windows"),
        f("openings", F::List(&OPENINGS), "Its openings without a door"),
    ],
};

static FLOOR_PART: Kind = Kind {
    list: "floor",
    one: "floor",
    about: "The floor of a room: its material as a text, false for none, or an object",
    common: false,
    fields: &[
        f("material", F::Material, "Finish"),
        f("thickness", F::Size, "Thickness, down from the level; 0.2 m when left out"),
        f("above", F::Len, "Its top over the level"),
        f("outline", F::Vertices, "Its own outline, when it is not that of the room"),
        f("holes", F::Holes, "Holes in it, when they are not those of the room"),
    ],
};
static CEILING_PART: Kind = Kind {
    list: "ceiling",
    one: "ceiling",
    about: "The ceiling of a room: its material as a text, false for none, or an object",
    common: false,
    fields: &[
        f("material", F::Material, "Finish"),
        f("height", F::Size, "Height of its underside over the floor of the level"),
        f("thickness", F::Size, "Thickness; 0.015 m when left out"),
        f("outline", F::Vertices, "Its own outline, when it is not that of the room"),
        f("holes", F::Holes, "Holes in it, when they are not those of the room"),
    ],
};
pub static ROOMS: Kind = Kind {
    list: "rooms",
    one: "room",
    about: "Rooms: a point inside the walls (or an outline) gets a floor and a ceiling",
    common: false,
    fields: &[
        f("id", F::Text, "A name of your own for it; its objects are called <id>.floor and <id>.ceiling"),
        f("name", F::Text, "The name of the room: \"Kitchen\""),
        f("level", F::Text, "Its level, by name; left out: the level nearest to zero"),
        f("at", F::Point, "A point inside it, where walls of its level join all round"),
        f("outline", F::Vertices, "Or: its outline"),
        f("holes", F::Holes, "Holes: outlines, or ids of stairs. Left out: where a stair climbs through"),
        f("floor", F::Part(&FLOOR_PART), "Its floor; a floor of oak when left out"),
        f("ceiling", F::Part(&CEILING_PART), "Its ceiling; painted white when left out"),
    ],
};

pub static SLABS: Kind = Kind {
    list: "slabs",
    one: "slab",
    about: "Flat pieces that are not the floor of a room: terraces, paths, balconies",
    common: true,
    fields: &[
        f("outline", F::Vertices, "Its outline"),
        f("holes", F::Holes, "Holes in it"),
        f("thickness", F::Size, "Thickness, down from its top; 0.15 m when left out"),
    ],
};
pub static ROOFS: Kind = Kind {
    list: "roofs",
    one: "roof",
    about: "Roofs over the walls of a level. A single one can be written as `roof`",
    common: true,
    fields: &[
        f("kind", F::Choice(&["gable", "hip", "shed", "flat"]), "Its form"),
        f("over", F::Point, "A point inside the building to cover; left out, with no outline: all the walls of the level"),
        f("outline", F::Vertices, "Or: the line of the walls under it"),
        f("angle", F::Angle, "Slope; 30 when left out"),
        f("overhang", F::Len, "How far it goes past the walls; 0.5 m (flat: 0) when left out"),
        f("thickness", F::Size, "Thickness; 0.2 m when left out"),
        f("ridge", F::Angle, "Direction of the ridge; along the longer side when left out"),
    ],
};
pub static STAIRS: Kind = Kind {
    list: "stairs",
    one: "stair",
    about: "Stairs from a level to the next",
    common: true,
    fields: &[
        f("kind", F::Choice(&["straight", "lShaped", "uShaped", "spiral"]), "Its form: an L turns to the right, a U comes back on its right"),
        f("at", F::Point, "The left end of its first step, seen by somebody about to climb (of a spiral: its middle)"),
        f("facing", F::Facing, "The way it climbs"),
        f("width", F::Size, "Width; 1 m when left out"),
        f("height", F::Size, "Height it climbs; to the next level when left out"),
        f("run", F::Size, "Length of all its treads together; 0.28 m for each step when left out"),
        f("steps", F::Count(500), "Number of steps"),
        f("railing", F::Flag, "With a railing; true when left out"),
    ],
};
pub static RAILINGS: Kind = Kind {
    list: "railings",
    one: "railing",
    about: "Railings and balustrades",
    common: true,
    fields: &[
        f("points", F::Points3, "The path of its foot"),
        f("height", F::Size, "Height; 1 m when left out"),
        f("glass", F::Flag, "Glass panels instead of bars"),
    ],
};
pub static COLUMNS: Kind = Kind {
    list: "columns",
    one: "column",
    about: "Columns and posts",
    common: true,
    fields: &[
        f("at", F::Point, "The middle of its foot"),
        f("width", F::Size, "Width; 0.3 m when left out"),
        f("depth", F::Size, "Depth; the width when left out"),
        f("diameter", F::Size, "Or: diameter of a round one"),
        f("height", F::Size, "Height; up to the next level when left out"),
        f("rotation", F::Angle, "Turned by"),
    ],
};
pub static BEAMS: Kind = Kind {
    list: "beams",
    one: "beam",
    about: "Beams, along the middle of their top",
    common: true,
    fields: &[
        f("from", F::Point3, "One end; without a height: at the top of the level"),
        f("to", F::Point3, "The other end"),
        f("width", F::Size, "Width; 0.2 m when left out"),
        f("height", F::Size, "Height; 0.4 m when left out"),
    ],
};
pub static FOOTINGS: Kind = Kind {
    list: "footings",
    one: "footing",
    about: "Foundations under walls; their top is at the level",
    common: true,
    fields: &[
        f("points", F::Vertices, "Its path"),
        f("close", F::Flag, "Join the last point to the first"),
        f("width", F::Size, "Width; 0.6 m when left out"),
        f("height", F::Size, "How deep it goes; 0.3 m when left out"),
    ],
};
pub static FURNITURE: Kind = Kind {
    list: "furniture",
    one: "piece of furniture",
    about: "Anything of the component library: furniture, bathroom and kitchen fittings, appliances, lamps, plants, vehicles, street furniture, people",
    common: true,
    fields: &[
        f("component", F::Text, "Id in the library (model3d.components lists them): \"sofa\", \"chair.dining\""),
        f("at", F::Point, "The middle of its back"),
        f("center", F::Point, "Or: the middle of it"),
        f("wall", F::Text, "Or: with its back to this wall (id). Say where with `along` or `at`"),
        f("along", F::Len, "With `wall`: distance along the wall, from its first point to the middle of the piece"),
        f("side", F::Choice(&["left", "right"]), "With `wall`: the side of the wall, looking along it; left out: the side with a room"),
        f("room", F::Text, "With `wall`: id of the room it stands in, to choose the side"),
        f("around", F::Text, "Or: `count` of them around this table (id), facing it. They get the ids <id>.1, <id>.2 ..."),
        f("count", F::Count(200), "With `around`: how many; 4 when left out"),
        f("on", F::Text, "Or: on top of this piece (id), in its middle unless `at` says where; person.sitting sits down on it"),
        f("gap", F::Len, "With `wall` or `around`: the space left; 0 to a wall, 0.05 m to a table when left out"),
        f("facing", F::Facing, "Where its front looks; away from the wall when it is near one and this is left out"),
        f("width", F::Size, "Size along its back"),
        f("depth", F::Size, "Size from back to front"),
        f("height", F::Size, "Height"),
        f(
            "open",
            F::Shares,
            "How far its doors and drawers stand open, 0 to 1: one number for all, or a list with one for each part of model3d.parts, lamps with them. Curtains: 1 is drawn aside",
        ),
        f("lit", F::Num, "Whether its lamp or screen is on: 1 or 0, or how bright. Lamps are on when left out, screens off"),
        f("params", F::Numbers, "Other options of the component, numbers or the words of a choice: {\"seats\": 6}, {\"hair\": \"long\"}"),
    ],
};
pub static SERVICES: Kind = Kind {
    list: "services",
    one: "service",
    about: "Pipes, ducts and cables",
    common: true,
    fields: &[
        f("kind", F::Choice(&["pipe", "duct", "cable"]), "What it is"),
        f(
            "system",
            F::Choice(&["coldWater", "hotWater", "drainage", "vent", "gas", "supplyAir", "returnAir", "exhaustAir", "electrical", "data"]),
            "What it carries",
        ),
        f("points", F::Points3, "Its path; without heights: under the ceiling"),
        f("diameter", F::Size, "Diameter of a pipe, cable or round duct"),
        f("width", F::Size, "Width of a duct"),
        f("height", F::Size, "Height of a duct"),
        f("corner", F::Len, "Radius of its bends"),
    ],
};
pub static LIGHTS: Kind = Kind {
    list: "lights",
    one: "light",
    about: "Light without a lamp to see, or (with `component`) lamps of the library",
    common: true,
    fields: &[
        f("kind", F::Choice(&["point", "spot", "area", "sun"]), "Its form"),
        f("component", F::Text, "Or: a lamp of the library, such as \"lamp.pendant\""),
        f("at", F::Point3, "Where it is; without a height: under the ceiling"),
        f("target", F::Point3, "The point it lights; straight down when left out"),
        f("facing", F::Facing, "Where the front of a lamp of the library looks"),
        f("power", F::Num, "Watts of light"),
        f("temperature", F::Num, "Colour as a temperature in kelvin: 2700 warm, 4000 neutral, 6500 daylight"),
        f("lightColor", F::Color, "Or: its colour"),
        f("width", F::Size, "Size of a panel"),
        f("depth", F::Size, "Size of a panel the other way"),
        f("angle", F::Angle, "Full angle of a spot"),
        f("blend", F::Num, "Soft edge of a spot, 0 to 1"),
    ],
};
static TIERS: Kind = Kind {
    list: "tiers",
    one: "tier",
    about: "Storeys with one outline, from the ground up",
    common: false,
    fields: &[
        f("floors", F::Count(400), "How many storeys; the first tier has the ground floor too"),
        f("height", F::Size, "Or: its height, from which its storeys are counted"),
        f("inset", F::Len, "How far its fronts stand back from those of the tier below"),
        f("outline", F::Vertices, "Or: an outline of its own"),
        f("front", F::Choice(super::super::fronts::FRONTS), "Its fronts, when they are not those of the building"),
    ],
};
pub static BUILDINGS: Kind = Kind {
    list: "buildings",
    one: "building",
    about: "Whole buildings by rule, for streets and cities: an outline with storeys, windows, shops, bands, parapet and what stands on the roof, as one object",
    common: true,
    fields: &[
        f("outline", F::Vertices, "Its outline on the ground; a third number bends the side that follows. It may be concave"),
        f("holes", F::Holes, "Courtyards"),
        f("floors", F::Count(400), "Storeys with the ground floor, all with the same outline; 5 when left out"),
        f("height", F::Size, "Or: height of its roof; its storeys are fitted to it"),
        f("tiers", F::List(&TIERS), "Or: storeys in tiers, for a building that steps back: [{\"floors\": 12}, {\"floors\": 20, \"inset\": 4}]"),
        f("floorHeight", F::Size, "Height of a storey; 3.4 m when left out"),
        f("groundHeight", F::Size, "Height of the ground floor; 4.5 m when left out"),
        f(
            "front",
            F::Choice(super::super::fronts::FRONTS),
            "Separate windows, bands of glass, a curtain wall of glass with a grid of bars, or a deep grid of piers and beams with glass behind",
        ),
        f("ground", F::Choice(super::super::fronts::GROUNDS), "Shops, the same as over it, or no openings"),
        f("awnings", F::Num, "Share of its shops with an awning, 0 to 1; 0.35 when left out"),
        f(
            "names",
            F::Text,
            "Names over its shops from the first side of the outline on, with | between them: \"MOSS AND LAMP | PHARMACY\"; nothing between two: no sign; left out, and after the last: words such as BOOKS",
        ),
        f(
            "bay",
            F::Len,
            "From window to window, or from bar to bar; left out: 1.6 m for curtain, about 3 m for the others. It is fitted to every front",
        ),
        f("windowWidth", F::Size, "Width of its windows; left out: by the bay"),
        f("windowHeight", F::Size, "Height of its windows; left out: by the storey"),
        f("sill", F::Size, "Wall under its windows; left out: by the storey"),
        f("bands", F::Choice(super::super::fronts::BANDS), "Mouldings: at the top of every tier and over the shops, at every floor too, or none"),
        f("parapet", F::Len, "Height of the wall round its roofs; 1 m when left out, 0 for none"),
        f("plant", F::Flag, "Machines on the roof; true when left out"),
        f("lit", F::Num, "Share of its windows with light, 0 to 1"),
        f("seed", F::Num, "Another number lights other windows, gives the shops other colours and moves the machines"),
        f(
            "age",
            F::Num,
            "How old and lived in, 0 to 1: with separate windows air conditioners in some of them, and from 0.5 on fire escapes before houses of up to 9 storeys; 0 when left out",
        ),
        f("simple", F::Flag, "Less detail, for buildings far away: flat windows, no bars and no awnings"),
        f("blind", F::Vertices, "A point near every front without windows, such as one against a neighbour: [[10, 5]]"),
    ],
};
pub static TEXTS: Kind = Kind {
    list: "texts",
    one: "text",
    about: "Letters in space: signs over shops, names on a roof, numbers on a wall",
    common: true,
    fields: &[
        f("text", F::Text, "What it says; a line break starts another line"),
        f("wall", F::Text, "On this wall (id), on its outside. Say where with `along` and `above`; on a round wall it follows it"),
        f(
            "along",
            F::Len,
            "With `wall`: distance along the wall to the middle of the text, or to an end with `align`; the middle of the wall when left out",
        ),
        f("side", F::Choice(&["left", "right"]), "With `wall`: the side of the wall, looking along it; left out: the side without a room"),
        f("room", F::Text, "With `wall`: inside, in this room (id)"),
        f("gap", F::Len, "With `wall`: the space behind the letters"),
        f(
            "at",
            F::Point3,
            "Or: its foot, the middle of its back (an end with `align`); the third number is the height of its last line over the floor",
        ),
        f("facing", F::Facing, "With `at`: the side it is read from; south when left out"),
        f("height", F::Size, "Height of a capital letter; 0.3 m when left out"),
        f("depth", F::Size, "How far the letters stand out; a fifth of their height when left out"),
        f("font", F::Text, "Font: \"Liberation Sans\" (the usual one), \"Liberation Serif\", \"Liberation Mono\", or another the program has"),
        f("bold", F::Flag, "Its bold face"),
        f("italic", F::Flag, "Its italic face"),
        f("spacing", F::Num, "From letter to letter: 1 is the usual one, 1.2 wider"),
        f("align", F::Choice(super::super::solids::ALIGNS), "Which part of each line stands at `at`"),
        f(
            "radius",
            F::Len,
            "Along a round front of this radius: above zero in front of a round building, below zero inside a round room. With `wall` it is that of the wall",
        ),
    ],
};
pub static CAMERAS: Kind = Kind {
    list: "cameras",
    one: "camera",
    about: "Points of view for pictures",
    common: true,
    fields: &[
        f("from", F::Point3, "The eye; without a height: 1.6 m over the floor"),
        f("to", F::Point3, "What it looks at; without a height: level with the eye"),
        f("lens", F::Num, "Lens in millimetres: 24 for rooms, 35 for a house"),
        f("fov", F::Angle, "Or: horizontal angle of view"),
        f("ortho", F::Len, "Or: width of a view without perspective"),
        f("exposure", F::Num, "Brightness of its picture; 1 is normal"),
        f("active", F::Flag, "Make it the camera of the pictures"),
        f("grade", F::Grade, "The colour of its own pictures, in place of `render.grade`"),
        f("look", F::Text, "The look of its own pictures (render.look lists them), or none"),
    ],
};

/// The kinds of entries, in the order they are made.
pub static KINDS: [&Kind; 18] = [
    &WALLS, &DOORS, &WINDOWS, &OPENINGS, &STAIRS, &ROOMS, &SLABS, &FOOTINGS, &COLUMNS, &BEAMS, &ROOFS, &RAILINGS, &FURNITURE, &SERVICES, &BUILDINGS,
    &TEXTS, &LIGHTS, &CAMERAS,
];

pub static LEVELS: Kind = Kind {
    list: "levels",
    one: "level",
    about: "Storeys of the building, by name. Moving one moves what stands on it",
    common: false,
    fields: &[
        f("name", F::Text, "Its name: \"Ground floor\""),
        f("rename", F::Text, "A new name for it"),
        f("elevation", F::Len, "Height of its floor"),
        f("height", F::Size, "From its floor to the next floor"),
    ],
};

// ---------- problems ----------

/// Something a document says that cannot be done, or should be looked at.
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    /// Where in the document: `walls[2].doors[0].width`.
    pub path: String,
    pub message: String,
    pub suggestion: String,
}

impl Note {
    pub fn new(path: impl Into<String>, message: impl Into<String>, suggestion: impl Into<String>) -> Note {
        Note { path: path.into(), message: message.into(), suggestion: suggestion.into() }
    }
    pub fn json(&self) -> Value {
        json!({ "path": self.path, "message": self.message, "suggestion": self.suggestion })
    }
}

pub fn join(path: &str, key: &str) -> String {
    if path.is_empty() { key.to_string() } else { format!("{path}.{key}") }
}

/// Most points of one path, and most holes.
const MAX_POINTS: usize = super::super::check::MAX_VERTICES;
/// Most entries of a list inside an entry.
const MAX_INNER: usize = super::super::check::MAX_OPENINGS;

impl Kind {
    pub fn all(&self) -> impl Iterator<Item = &'static Field> + use<> {
        let common: &'static [Field] = if self.common { COMMON } else { &[] };
        self.fields.iter().chain(common.iter().filter(|c| !self.fields.iter().any(|f| f.key == c.key)))
    }
    pub fn field(&self, key: &str) -> Option<&'static Field> {
        self.all().find(|f| f.key == key)
    }
}

/// Reads entries of one document.
pub struct Reader<'a> {
    pub unit: Unit,
    pub materials: &'a dyn Fn(&str) -> bool,
    pub problems: Vec<Note>,
}

impl Reader<'_> {
    fn say(&mut self, path: &str, message: impl Into<String>, suggestion: impl Into<String>) {
        self.problems.push(Note::new(path, message, suggestion));
    }

    /// An entry with every length in drawing units; `None` when something in it is wrong (every
    /// problem is noted). Entries that are `null` stay, to say "as if it had never been given".
    pub fn entry(&mut self, k: &Kind, v: &Value, path: &str) -> Option<Map<String, Value>> {
        let Some(o) = v.as_object() else {
            self.say(path, format!("Each {} must be an object.", k.one), example_of(k));
            return None;
        };
        let mut fine = true;
        let mut out = Map::new();
        for (key, x) in o {
            let at = join(path, key);
            let Some(field) = k.field(key) else {
                let names: Vec<&str> = k.all().map(|f| f.key).collect();
                let near = closest(key, names.iter().copied());
                let hint = near
                    .map_or_else(|| format!("Use {}.", names.join(", ")), |n| format!("Did you mean `{n}`? The fields are {}.", names.join(", ")));
                self.say(&at, format!("A {} has no field `{key}`.", k.one), hint);
                fine = false;
                continue;
            };
            if x.is_null() {
                out.insert(key.clone(), Value::Null);
            } else {
                match self.value(field, x, &at) {
                    Some(x) => {
                        out.insert(key.clone(), x);
                    }
                    None => fine = false,
                }
            }
        }
        fine.then_some(out)
    }

    fn value(&mut self, field: &Field, v: &Value, at: &str) -> Option<Value> {
        let k = field.key;
        let wrong = |s: &mut Self, what: &str, how: &str| {
            s.say(at, format!("`{k}` must be {what}."), how.to_string());
            None
        };
        let unit = self.unit;
        let example = |m: f64| round(m * unit.per_metre / unit.scale, unit.decimals());
        match field.form {
            F::Text => match v {
                Value::String(t) if t.len() <= 1000 => Some(json!(t.trim())),
                Value::Number(n) => Some(json!(n.to_string())),
                _ => wrong(self, "text", "Write it between quotes."),
            },
            F::Material => {
                let Some(t) = v.as_str().map(str::trim) else {
                    return wrong(self, "the name of a material", "For example \"floor.oak\"; model3d.materials lists them.");
                };
                if (self.materials)(t) {
                    return Some(json!(t));
                }
                let near = closest(t, catalogue::library_materials().iter().map(|m| m.name.as_str())).map(|n| format!("Did you mean \"{n}\"? "));
                self.say(
                    at,
                    format!("There is no material \"{t}\"."),
                    format!("{}model3d.materials lists them; `materials` makes new ones.", near.unwrap_or_default()),
                );
                None
            }
            F::Color => {
                if color_value("", v).is_ok()
                    || matches!(v, Value::Array(a) if a.len() == 3 && a.iter().all(|n| n.as_f64().is_some_and(|n| (0.0..=1.0).contains(&n))))
                {
                    return Some(v.clone());
                }
                wrong(self, "a colour", "Write a name (\"red\") or \"#rrggbb\".")
            }
            F::Flag => v.as_bool().map(|b| json!(b)).or_else(|| wrong(self, "true or false", "Write true or false, without quotes.")),
            F::Num | F::Angle => match v.as_f64().filter(|n| bidcad_geom::in_range(*n)) {
                Some(n) => Some(json!(n)),
                None if matches!(field.form, F::Angle) => wrong(self, "an angle in degrees", "For example 90."),
                None => wrong(self, "a number", "For example 1."),
            },
            F::Count(max) => match v.as_f64().filter(|n| *n >= 1.0 && n.fract() == 0.0 && *n <= max as f64) {
                Some(n) => Some(json!(n as u64)),
                None => wrong(self, &format!("a whole number from 1 to {max}"), "For example 4."),
            },
            F::Len => unit.read(v).map(|n| json!(n)).or_else(|| {
                wrong(self, "a length", &format!("Write a number in {} ({}), or a text with its unit (\"250 mm\").", unit.name, example(0.25)))
            }),
            F::Size => match unit.read(v) {
                Some(n) if n > 0.0 => Some(json!(n)),
                Some(_) => wrong(self, "greater than zero", &format!("For example {}.", example(1.0))),
                None => {
                    wrong(self, "a length", &format!("Write a number in {} ({}), or a text with its unit (\"250 mm\").", unit.name, example(0.25)))
                }
            },
            F::Point => self
                .point(v, 2..=3)
                .map(|p| json!([p.first(), p.get(1)]))
                .or_else(|| wrong(self, "a point", &format!("Write [x, y] in {}, for example [{}, {}].", unit.name, example(2.5), example(3.0)))),
            F::Point3 => self.point(v, 2..=3).map(|p| json!(p)).or_else(|| {
                wrong(
                    self,
                    "a point",
                    &format!("Write [x, y] or [x, y, height] in {}, for example [{}, {}, {}].", unit.name, example(2.5), example(3.0), example(1.2)),
                )
            }),
            F::Facing => self.facing(v).or_else(|| {
                wrong(
                    self,
                    "a direction",
                    "Write degrees (0 is right on the sheet, 90 is up), \"north\", \"south\", \"east\" or \"west\", or a point [x, y] to face.",
                )
            }),
            F::Vertices | F::Points3 => self.points(k, v, at, matches!(field.form, F::Vertices)),
            F::Holes => {
                let Some(a) = v.as_array().filter(|a| a.len() <= 1000) else {
                    return wrong(self, "a list of holes", "Each hole is an outline [[x, y], ...] or the id of a stair.");
                };
                let mut out = Vec::new();
                for (i, h) in a.iter().enumerate() {
                    out.push(if h.is_string() { h.clone() } else { self.points("holes", h, &format!("{at}[{i}]"), true)? });
                }
                Some(Value::Array(out))
            }
            F::Choice(names) => {
                let found = v.as_str().and_then(|t| names.iter().find(|n| n.eq_ignore_ascii_case(t.trim().replace([' ', '-', '_'], "").as_str())));
                found.map(|n| json!(n)).or_else(|| {
                    let near = v.as_str().and_then(|t| closest(t, names.iter().copied()));
                    let hint =
                        near.map_or_else(|| format!("The usual one is \"{}\".", names.first().unwrap_or(&"")), |n| format!("Did you mean \"{n}\"?"));
                    wrong(self, &format!("one of: {}", names.join(", ")), &hint)
                })
            }
            F::Shares => {
                let one = |v: &Value| v.as_f64().is_some_and(|n| (-1.0..=1.0).contains(&n));
                let all = v.as_array().is_some_and(|l| !l.is_empty() && l.len() <= 400 && l.iter().all(one));
                if one(v) || all {
                    Some(v.clone())
                } else {
                    wrong(self, "a number from 0 to 1", "For example 1, or [1, 0] for each leaf of a double door.")
                }
            }
            F::Texts | F::Numbers => {
                let numbers = matches!(field.form, F::Numbers);
                let Some(o) = v.as_object().filter(|o| o.len() <= 256) else {
                    let how = if numbers { "{\"seats\": 6}" } else { "{\"key\": \"text\"}" };
                    return wrong(self, "an object of names and values", &format!("For example {how}."));
                };
                let mut out = Map::new();
                for (key, x) in o {
                    let x = match x {
                        Value::Null => Value::Null,
                        _ if numbers && Component::is_length(key) && unit.read(x).is_some() => json!(unit.read(x)),
                        Value::Number(n) if numbers => json!(n.as_f64()),
                        // The word of a choice: the component tells what it stands for.
                        Value::String(t) if numbers && t.len() < 40 => json!(t),
                        Value::Bool(b) if numbers => json!(f64::from(u8::from(*b))),
                        _ if numbers => {
                            self.say(&join(at, key), format!("`{key}` must be a number."), "For example 6.");
                            return None;
                        }
                        Value::String(t) => json!(t),
                        Value::Number(_) | Value::Bool(_) => json!(x.to_string()),
                        _ => {
                            self.say(&join(at, key), format!("`{key}` must be text."), "Write it between quotes.");
                            return None;
                        }
                    };
                    out.insert(key.clone(), x);
                }
                Some(Value::Object(out))
            }
            F::List(kind) => {
                let Some(a) = v.as_array() else {
                    return wrong(self, "a list", &format!("For example [{}].", example_of(kind)));
                };
                if a.len() > MAX_INNER {
                    return wrong(self, &format!("a list of at most {MAX_INNER} entries"), "Share them among several walls.");
                }
                // One that is wrong does not take the others, nor the wall, with it.
                let list: Vec<Value> =
                    a.iter().enumerate().map(|(i, x)| self.entry(kind, x, &format!("{at}[{i}]")).map_or(Value::Null, Value::Object)).collect();
                Some(Value::Array(list))
            }
            F::Part(kind) => match v {
                Value::Bool(b) => Some(json!(b)),
                Value::String(_) => {
                    let m = kind.field("material")?;
                    Some(json!({ "material": self.value(m, v, at)? }))
                }
                _ => self.entry(kind, v, at).map(Value::Object),
            },
            F::Grade => match super::super::grade::checked(v) {
                Ok(g) => Some(g),
                Err(e) => {
                    self.say(at, e, "For example {\"contrast\": 10, \"temperature\": 8}; render.grade tells the names.");
                    None
                }
            },
        }
    }

    fn point(&self, v: &Value, count: std::ops::RangeInclusive<usize>) -> Option<Vec<f64>> {
        let list: Vec<&Value> = match v {
            Value::Array(a) => a.iter().take(4).collect(),
            Value::Object(o) if o.keys().all(|k| matches!(k.as_str(), "x" | "y" | "z")) => {
                let mut v = vec![o.get("x")?, o.get("y")?];
                v.extend(o.get("z"));
                v
            }
            _ => return None,
        };
        if !count.contains(&list.len()) {
            return None;
        }
        list.into_iter().map(|n| self.unit.read(n)).collect()
    }

    /// Points with a bulge (`flat`) or with a height.
    fn points(&mut self, key: &str, v: &Value, at: &str, flat: bool) -> Option<Value> {
        let form = if flat { "[x, y] or [x, y, bulge]" } else { "[x, y] or [x, y, height]" };
        let Some(a) = v.as_array() else {
            self.say(at, format!("`{key}` must be a list of points."), format!("Write [[x, y], [x, y], ...]; each point is {form}."));
            return None;
        };
        if a.len() > MAX_POINTS {
            self.say(
                at,
                format!("`{key}` has {} points: the most is {MAX_POINTS}.", a.len()),
                "Use fewer points, or share them among several entries.",
            );
            return None;
        }
        let mut out = Vec::with_capacity(a.len());
        for (i, p) in a.iter().enumerate() {
            let read = if flat {
                let bulge = p.get(2).or_else(|| p.get("bulge"));
                let b = bulge.map_or(Some(0.0), |b| b.as_f64().filter(|b| b.is_finite() && b.abs() < 1e6));
                let xy = match p {
                    Value::Array(a) if (2..=3).contains(&a.len()) => a.first().zip(a.get(1)),
                    Value::Object(o) => o.get("x").zip(o.get("y")),
                    _ => None,
                };
                xy.and_then(|(x, y)| Some(vec![self.unit.read(x)?, self.unit.read(y)?, b?]))
            } else {
                self.point(p, 2..=3)
            };
            let Some(p) = read else {
                self.say(
                    &format!("{at}[{i}]"),
                    format!("This point must be {form}, with numbers in {}.", self.unit.name),
                    "Coordinates are finite numbers, without units inside the list.",
                );
                return None;
            };
            out.push(json!(p));
        }
        Some(Value::Array(out))
    }

    /// Degrees, or a point in drawing units.
    fn facing(&self, v: &Value) -> Option<Value> {
        match v {
            Value::Number(n) => n.as_f64().filter(|n| bidcad_geom::in_range(*n)).map(|n| json!(n)),
            Value::String(t) => {
                let word = t.trim().to_ascii_lowercase();
                let known = [
                    ("east", 0.0),
                    ("right", 0.0),
                    ("northeast", 45.0),
                    ("north", 90.0),
                    ("up", 90.0),
                    ("northwest", 135.0),
                    ("west", 180.0),
                    ("left", 180.0),
                    ("southwest", 225.0),
                    ("south", 270.0),
                    ("down", 270.0),
                    ("southeast", 315.0),
                ];
                let found = known.iter().find(|(n, _)| *n == word).map(|(_, a)| *a);
                found.or_else(|| word.parse::<f64>().ok().filter(|n| bidcad_geom::in_range(*n))).map(|a| json!(a))
            }
            _ => self.point(v, 2..=2).map(|p| json!(p)),
        }
    }
}

/// An entry of the drawing (in drawing units) as it is written in a document.
pub fn written(k: &Kind, e: &Map<String, Value>, u: &Unit) -> Map<String, Value> {
    let len = |v: &Value| v.as_f64().map_or_else(|| v.clone(), |n| json!(u.out(n)));
    let point = |v: &Value, bulge: bool| match v.as_array() {
        Some(a) => {
            let mut p: Vec<Value> =
                a.iter().enumerate().map(|(i, n)| if bulge && i == 2 { json!(round(n.as_f64().unwrap_or(0.0), 9)) } else { len(n) }).collect();
            if bulge && p.len() == 3 && p.last().and_then(Value::as_f64) == Some(0.0) {
                p.pop();
            }
            json!(p)
        }
        None => v.clone(),
    };
    let points = |v: &Value, bulge: bool| match v.as_array() {
        Some(a) => Value::Array(a.iter().map(|p| point(p, bulge)).collect()),
        None => v.clone(),
    };
    let mut out = Map::new();
    // In the order of the table, which is the order people read.
    for f in k.all() {
        let Some(v) = e.get(f.key).filter(|v| !v.is_null()) else { continue };
        let v = match f.form {
            F::Len | F::Size => len(v),
            F::Angle | F::Num => v.as_f64().map_or_else(|| v.clone(), |n| json!(round(n, 6))),
            F::Facing if v.is_number() => v.as_f64().map_or_else(|| v.clone(), |n| json!(round(n, 6))),
            F::Facing | F::Point | F::Point3 => point(v, false),
            F::Vertices => points(v, true),
            F::Points3 => points(v, false),
            F::Holes => match v.as_array() {
                Some(a) => Value::Array(a.iter().map(|h| points(h, true)).collect()),
                None => v.clone(),
            },
            F::Shares => match v.as_array() {
                Some(l) => l.iter().map(|n| n.as_f64().map_or_else(|| n.clone(), |n| json!(round(n, 6)))).collect(),
                None => v.as_f64().map_or_else(|| v.clone(), |n| json!(round(n, 6))),
            },
            F::Numbers => match v.as_object() {
                Some(o) => Value::Object(
                    o.iter()
                        .map(|(k, n)| {
                            (k.clone(), if Component::is_length(k) { len(n) } else { n.as_f64().map_or_else(|| n.clone(), |n| json!(round(n, 6))) })
                        })
                        .collect(),
                ),
                None => v.clone(),
            },
            F::List(kind) => match v.as_array() {
                Some(a) => Value::Array(a.iter().filter_map(Value::as_object).map(|o| Value::Object(written(kind, o, u))).collect()),
                None => v.clone(),
            },
            F::Part(kind) => match v.as_object() {
                Some(o) => {
                    let o = written(kind, o, u);
                    // Only a finish: the short form.
                    match (o.len(), o.get("material")) {
                        (1, Some(m)) => m.clone(),
                        _ => Value::Object(o),
                    }
                }
                None => v.clone(),
            },
            _ => v.clone(),
        };
        out.insert(f.key.into(), v);
    }
    out
}

fn example_of(k: &Kind) -> String {
    match k.list {
        "walls" => r#"{"id": "w1", "points": [[0, 0], [5, 0]]}"#,
        "doors" => r#"{"id": "D1", "middle": 1.5}"#,
        "windows" => r#"{"id": "W1", "middle": 3, "width": 1.5}"#,
        "openings" => r#"{"at": [2, 0], "width": 1}"#,
        "rooms" => r#"{"id": "living", "name": "Living", "at": [2, 2]}"#,
        "slabs" => r#"{"id": "terrace", "outline": [[0, 0], [4, 0], [4, -3], [0, -3]]}"#,
        "roofs" => r#"{"id": "roof", "kind": "gable"}"#,
        "stairs" => r#"{"id": "stair", "at": [1, 1], "facing": "north"}"#,
        "furniture" => r#"{"id": "sofa", "component": "sofa", "wall": "w1", "along": 2.5}"#,
        "services" => r#"{"kind": "pipe", "system": "coldWater", "points": [[0, 0, 2.5], [3, 0, 2.5]]}"#,
        "lights" => r#"{"kind": "point", "at": [2, 2]}"#,
        "cameras" => r#"{"from": [0, 0], "to": [3, 3]}"#,
        "buildings" => r#"{"id": "tower", "outline": [[0, 0], [24, 0], [24, 18], [0, 18]], "floors": 12, "lit": 0.3}"#,
        "texts" => r#"{"id": "sign", "text": "CAFE", "wall": "w1", "along": 2.5, "above": 2.2, "height": 0.4}"#,
        "levels" => r#"{"name": "Ground floor", "elevation": 0, "height": 3}"#,
        "floor" | "ceiling" => r#"{"material": "floor.oak"}"#,
        "railings" => r#"{"points": [[0, 0], [3, 0]]}"#,
        "columns" => r#"{"at": [2, 2]}"#,
        "beams" => r#"{"from": [0, 0], "to": [4, 0]}"#,
        _ => r#"{"points": [[0, 0], [5, 0]]}"#,
    }
    .to_string()
}

/// A short entry of a kind, for help.
pub fn sample(k: &Kind) -> Value {
    serde_json::from_str(&example_of(k)).unwrap_or(Value::Null)
}

/// The JSON schema of a kind of entry.
pub fn schema(k: &Kind) -> Value {
    let point = json!({ "type": "array", "items": { "type": ["number", "string"] }, "minItems": 2, "maxItems": 3 });
    let length = json!({ "type": ["number", "string"] });
    let mut props = Map::new();
    for f in k.all() {
        let mut v = match f.form {
            F::Text | F::Material => json!({ "type": "string" }),
            F::Color => json!({ "type": ["string", "integer", "array"] }),
            F::Flag => json!({ "type": "boolean" }),
            F::Num | F::Angle => json!({ "type": "number" }),
            F::Count(max) => json!({ "type": "integer", "minimum": 1, "maximum": max }),
            F::Len | F::Size => length.clone(),
            F::Point | F::Point3 => point.clone(),
            F::Facing => json!({ "anyOf": [{ "type": "number" }, { "enum": ["north", "south", "east", "west"] }, point] }),
            F::Vertices | F::Points3 => json!({ "type": "array", "items": point }),
            F::Holes => json!({ "type": "array", "items": { "anyOf": [{ "type": "string" }, { "type": "array", "items": point }] } }),
            F::Choice(names) => json!({ "enum": names }),
            F::Texts => json!({ "type": "object", "additionalProperties": { "type": "string" } }),
            F::Shares => json!({ "anyOf": [{ "type": "number" }, { "type": "array", "items": { "type": "number" } }] }),
            F::Numbers => json!({ "type": "object", "additionalProperties": { "type": ["number", "string"] } }),
            F::List(kind) => json!({ "type": "array", "items": schema(kind) }),
            F::Part(kind) => json!({ "anyOf": [{ "type": "boolean" }, { "type": "string" }, schema(kind)] }),
            F::Grade => super::super::grade::schema(),
        };
        if let Some(o) = v.as_object_mut() {
            o.insert("description".into(), json!(f.about));
        }
        props.insert(f.key.into(), v);
    }
    json!({ "type": "object", "description": k.about, "properties": props, "additionalProperties": false })
}

pub static SUN: Kind = Kind {
    list: "sun",
    one: "sun",
    about: "The sun: by its direction, or by date and place",
    common: false,
    fields: &[
        f("on", F::Flag, "Whether it shines"),
        f("azimuth", F::Angle, "Direction, clockwise from north"),
        f("altitude", F::Angle, "Height over the horizon; under 0 it is evening (-1 to -6) or night"),
        f("strength", F::Num, "1 is a clear day"),
        f("date", F::Text, "Or: a day, \"2026-06-21\", with `latitude` and `longitude`"),
        f("time", F::Text, "Time of day there, \"14:30\""),
        f("latitude", F::Num, "Degrees, north positive"),
        f("longitude", F::Num, "Degrees, east positive"),
        f("utcOffset", F::Num, "Hours of its clock from Greenwich"),
    ],
};
pub static SITE: Kind = Kind {
    list: "site",
    one: "site",
    about: "The ground, and where north is",
    common: false,
    fields: &[
        f("north", F::Angle, "Direction of north, counter-clockwise from +X; 90 (up on the sheet) at first"),
        f("ground", F::Flag, "Whether the ground shows"),
        f("groundLevel", F::Len, "Its height"),
        f("groundMaterial", F::Material, "Its material"),
    ],
};
pub static RENDER: Kind = Kind {
    list: "render",
    one: "picture",
    about: "Settings of the pictures",
    common: false,
    fields: &[
        f("camera", F::Text, "Id of the camera they are taken from"),
        f("width", F::Count(16_384), "Pixels across"),
        f("height", F::Count(16_384), "Pixels down"),
        f("samples", F::Count(100_000), "Rays for each pixel: more is cleaner and slower"),
        f("exposure", F::Num, "Brighter or darker, in stops; 0 is normal"),
        f("skyStrength", F::Num, "Light of the sky; 1 is a clear day"),
        f("grade", F::Grade, "Light and colour of the finished pictures, all of it; nothing is rendered again"),
        f("look", F::Text, "A ready-made look of the pictures, not of a material (render.look lists them), or none"),
    ],
};
