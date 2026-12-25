//! The component library's catalogue: every object that can be placed by id.
//!
//! Sizes are listed in metres; in a drawing, lengths of `Shape3d::Component::params` are in
//! drawing units, and a missing parameter takes the size listed here. The middle of an object's
//! back is at the origin and its front faces +Y: it fills x from -w/2 to w/2 and y from 0 to d
//! (an object without a front too). In height:
//!
//! - furniture, appliances, plants, vehicles and people stand on z = 0 (the vanity hangs free
//!   over the floor with its top at h);
//! - what hangs on a wall has its lowest point at z = 0 (wall cabinets, hood, mirror, picture,
//!   towel rail, urinal, wall lamps, wall water heater, meters, electrical panel, switch,
//!   receptacle);
//! - what hangs from a ceiling reaches from z = 0 down to -h (downlight, pendant, chandelier,
//!   linear and ceiling lamp, supply diffuser, return grille, exhaust fan, smoke alarm);
//! - curtains reach from the hem at z = 0 to the rod at h, blinds from their bar at z = 0 when they
//!   are down to h;
//! - the kitchen sink and the cooktops are let into a worktop whose surface is z = 0: bowls and
//!   bodies go down from there, rim, tap, glass and grates stand up. A sink needs an opening in
//!   the worktop: `cabinet.base` and `kitchen.island` make their own with `sink` = 1, `sink_x`
//!   from their middle;
//! - the pool lies below z = 0 with its coping 4 cm above; the ground needs an opening there.
//!
//! `person.sitting` has the place of the chair it sits on: put both at the same point, facing the
//! same way (the seat is 0.45 m high, the feet stand on z = 0). `h` of a person is its height as it
//! stands, walks or sits. The arm of `signal.traffic` reaches from its mast at -X towards +X, with
//! `mirror` = 1 the other way; its lights face +Y, as do those of `signal.pedestrian`. The arm of a
//! street lamp reaches towards +Y. The doors of `bus.city` are at its right as it drives, at +X.
//!
//! A kitchen island is worked at from its front, with an overhang for stools at its back. The
//! chaise of a corner sofa is on the -X side, with `mirror` = 1 on the +X side.
//!
//! `w`, `d` and `h` are the size of the object itself: the chairs of `set.dining`,
//! `set.outdoor` and `table.meeting` (`seats` of them, all facing the table) stand outside it by up
//! to 65 cm, and what stands on
//! an object (pillows, the lamp of a nightstand, a television, taps, the mirror of a vanity), come
//! on top of it, as do the mirrors of a car, what a person carries, and the chaise of a corner sofa is as long as its own parameter says. Lengths may
//! go from a quarter of the default to six times it.

mod bathroom;
mod bedroom;
mod build;
mod decoration;
mod dining;
mod fittings;
mod inside;
mod kit;
mod kitchen;
mod lamps;
mod living;
mod outdoor;
mod people;
mod rig;
mod services;
mod street;
mod study;
#[cfg(test)]
mod tests;
mod vegetation;
mod vehicles;

use std::collections::BTreeMap;

use bidcad_doc::Category3d;

pub(crate) use build::keep;
pub use build::{Built, BuiltLight, BuiltPart, BuiltPiece, alike, build, movers};

/// A parameter with its default. `w` (along the back), `d` (depth), `h` (height), `chaise` (its
/// length from the back) `sink_x` (the sink's middle from the middle of the cabinets) and
/// `frame` (its width, 0 for none) are lengths in metres; the others are counts, watts of light, how white it is (0
/// warm, 1 neutral), seeds, choices ([`Component::choices`]), or 1 for yes (`sink`, `mirror`,
/// `coat`, `lights`, `slats`). How open something is, is no part of the list: [`Component::opens`].
pub type Param = (&'static str, f64);

/// One entry of the catalogue.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Component {
    pub id: &'static str,
    pub name: &'static str,
    pub category: Category3d,
    pub group: &'static str,
    pub params: &'static [Param],
}

impl Component {
    /// Whether a parameter is a length (drawing units in a drawing, metres here).
    pub fn is_length(param: &str) -> bool {
        matches!(param, "w" | "d" | "h" | "chaise" | "sink_x" | "mirror_h" | "frame")
    }
    /// The words for the values 0, 1, 2... of a parameter that is a choice; none for any other.
    pub fn choices(&self, param: &str) -> &'static [&'static str] {
        match param {
            "build" => &["average", "slim", "broad"],
            "hair" => &["short", "long", "tied", "cap"],
            "bag" => &["none", "backpack", "handbag"],
            "step" => &["heel down", "passing", "pushing off"],
            "light" if self.id == "signal.pedestrian" => &["off", "stop", "walk"],
            "light" => &["off", "red", "amber", "green"],
            "doors" if self.id == "shower" => &["hinged", "sliding"],
            "doors" => &["hinged", "sliding", "folding"],
            "coat" | "lights" | "mirror" | "sink" | "slats" => &["no", "yes"],
            _ => &[],
        }
    }
    /// Whether something in it can be opened or switched. It takes the parameters `open` (0 to 1, all
    /// that opens), `on` (0 to 1, what is switched) and `open1`, `open2`... for one of them.
    pub fn opens(&self) -> bool {
        self.id.starts_with("lamp.")
            || matches!(
                self.id,
                "nightstand"
                    | "wardrobe"
                    | "dresser"
                    | "tv.unit"
                    | "cabinet.display"
                    | "sideboard"
                    | "desk"
                    | "screen"
                    | "filing.cabinet"
                    | "cabinet.base"
                    | "cabinet.wall"
                    | "cabinet.tall"
                    | "kitchen.island"
                    | "oven"
                    | "range"
                    | "refrigerator"
                    | "dishwasher"
                    | "microwave"
                    | "toilet"
                    | "vanity"
                    | "shower"
                    | "washer"
                    | "dryer"
                    | "sink.laundry"
                    | "panel.electrical"
                    | "curtain"
                    | "blind"
            )
    }
    /// The value of a word for a parameter that is a choice.
    pub fn choice(&self, param: &str, word: &str) -> Option<f64> {
        self.choices(param).iter().position(|w| w.eq_ignore_ascii_case(word.trim())).map(|i| i as f64)
    }
    /// The listed default of a parameter.
    pub fn default(&self, param: &str) -> Option<f64> {
        self.params.iter().find(|(n, _)| *n == param).map(|(_, v)| *v)
    }
}

/// Every component, grouped by room.
pub fn catalogue() -> &'static [Component] {
    CATALOGUE
}

/// The component with this id.
pub fn find(id: &str) -> Option<&'static Component> {
    CATALOGUE.iter().find(|c| c.id == id)
}

/// What `person.sitting` is made for, in metres: the height of the seat, and its depth from the
/// person's own back line to where the knees bend. A `chair.dining` in the same place fits it.
pub const SITS: (f64, f64) = (0.45, 0.55);

/// Why there is no such thing as this component with these numbers, lengths in metres: a size out of its limits.
pub fn fault(id: &str, params: &BTreeMap<String, f64>) -> Option<String> {
    find(id).and_then(|c| build::Args::read(c, params).err())
}

/// How high one sits on a component, in metres over where it stands; `None` if it has no seat.
/// `params` are in metres.
pub fn seat(id: &str, params: &BTreeMap<String, f64>) -> Option<f64> {
    let made = build(id, params).ok()?;
    let seat = made.parts.iter().find(|p| p.name == "seat")?;
    seat.mesh.points.iter().map(|p| p.z).max_by(f64::total_cmp)
}

const fn c(id: &'static str, name: &'static str, category: Category3d, group: &'static str, params: &'static [Param]) -> Component {
    Component { id, name, category, group, params }
}

#[rustfmt::skip]
static CATALOGUE: &[Component] = &[
    // Bedroom
    c("bed.double", "Double bed", Category3d::Furniture, "bedroom", &[("w", 1.6), ("d", 2.05), ("h", 0.45)]),
    c("bed.single", "Single bed", Category3d::Furniture, "bedroom", &[("w", 0.95), ("d", 2.0), ("h", 0.45)]),
    c("nightstand", "Nightstand with lamp", Category3d::Furniture, "bedroom", &[("w", 0.45), ("d", 0.42), ("h", 0.5)]),
    c("wardrobe", "Built-in wardrobe", Category3d::Furniture, "bedroom", &[("w", 2.4), ("d", 0.6), ("h", 2.4), ("doors", 0.0)]),
    c("dresser", "Dresser", Category3d::Furniture, "bedroom", &[("w", 1.5), ("d", 0.45), ("h", 0.75)]),
    c("crib", "Crib", Category3d::Furniture, "bedroom", &[("w", 0.7), ("d", 1.3), ("h", 0.9)]),
    // Living
    c("sofa", "Sofa", Category3d::Furniture, "living", &[("w", 2.2), ("d", 0.95), ("h", 0.8)]),
    c("sofa.corner", "Corner sofa", Category3d::Furniture, "living", &[("w", 2.8), ("d", 0.95), ("h", 0.8), ("chaise", 1.7), ("mirror", 0.0)]),
    c("armchair", "Armchair", Category3d::Furniture, "living", &[("w", 0.8), ("d", 0.85), ("h", 0.8)]),
    c("chair.lounge", "Lounge chair", Category3d::Furniture, "living", &[("w", 0.75), ("d", 0.85), ("h", 0.85)]),
    c("table.coffee", "Coffee table", Category3d::Furniture, "living", &[("w", 1.2), ("d", 0.65), ("h", 0.38)]),
    c("table.side", "Side table", Category3d::Furniture, "living", &[("w", 0.45), ("d", 0.45), ("h", 0.5)]),
    c("console", "Console table", Category3d::Furniture, "living", &[("w", 1.4), ("d", 0.35), ("h", 0.78)]),
    c("tv.unit", "Media unit with television", Category3d::Furniture, "living", &[("w", 2.0), ("d", 0.42), ("h", 0.5)]),
    c("bookcase", "Bookcase with books", Category3d::Furniture, "living", &[("w", 1.2), ("d", 0.32), ("h", 2.0)]),
    c("bench", "Upholstered bench", Category3d::Furniture, "living", &[("w", 1.2), ("d", 0.4), ("h", 0.46)]),
    c("divider", "Slatted room divider", Category3d::Furniture, "living", &[("w", 2.0), ("d", 0.06), ("h", 2.2)]),
    c("fireplace", "Fireplace", Category3d::Fixture, "living", &[("w", 1.6), ("d", 0.35), ("h", 1.2)]),
    c("piano", "Upright piano", Category3d::Furniture, "living", &[("w", 1.5), ("d", 0.62), ("h", 1.22)]),
    // Dining
    c("chair.dining", "Dining chair", Category3d::Furniture, "dining", &[("w", 0.48), ("d", 0.55), ("h", 0.84)]),
    c("stool.bar", "Bar stool", Category3d::Furniture, "dining", &[("w", 0.42), ("d", 0.44), ("h", 0.9)]),
    c("table.dining", "Dining table", Category3d::Furniture, "dining", &[("w", 1.0), ("d", 2.2), ("h", 0.75)]),
    c("table.round", "Round dining table", Category3d::Furniture, "dining", &[("w", 1.2), ("d", 1.2), ("h", 0.75)]),
    c("set.dining", "Dining table with chairs", Category3d::Furniture, "dining", &[("w", 1.0), ("d", 2.2), ("h", 0.75), ("seats", 8.0)]),
    c("sideboard", "Sideboard", Category3d::Furniture, "dining", &[("w", 1.8), ("d", 0.45), ("h", 0.75)]),
    c("cabinet.display", "Glass display cabinet", Category3d::Furniture, "living", &[("w", 1.0), ("d", 0.4), ("h", 1.9)]),
    // Study
    c("desk", "Desk", Category3d::Furniture, "study", &[("w", 1.4), ("d", 0.65), ("h", 0.75)]),
    c("chair.office", "Office chair", Category3d::Furniture, "study", &[("w", 0.62), ("d", 0.62), ("h", 0.95)]),
    c("screen", "Computer screen", Category3d::Appliance, "study", &[("w", 0.7), ("d", 0.2), ("h", 0.5)]),
    c("filing.cabinet", "Filing cabinet", Category3d::Furniture, "study", &[("w", 0.45), ("d", 0.6), ("h", 1.0)]),
    c("table.meeting", "Meeting table with chairs", Category3d::Furniture, "study", &[("w", 1.2), ("d", 2.4), ("h", 0.75), ("seats", 8.0)]),
    // Kitchen
    c("cabinet.base", "Base cabinets with worktop", Category3d::Furniture, "kitchen", &[("w", 2.4), ("d", 0.6), ("h", 0.9), ("sink", 0.0), ("sink_x", 0.0)]),
    c("cabinet.wall", "Wall cabinets", Category3d::Furniture, "kitchen", &[("w", 2.4), ("d", 0.35), ("h", 0.7)]),
    c("cabinet.tall", "Tall cabinet", Category3d::Furniture, "kitchen", &[("w", 0.6), ("d", 0.6), ("h", 2.2)]),
    c("kitchen.island", "Kitchen island", Category3d::Furniture, "kitchen", &[("w", 2.4), ("d", 1.0), ("h", 0.9), ("sink", 0.0), ("sink_x", 0.0)]),
    c("kitchen.sink", "Kitchen sink and tap", Category3d::Fixture, "kitchen", &[("w", 0.8), ("d", 0.45), ("h", 0.2)]),
    c("cooktop.gas", "Gas cooktop", Category3d::Appliance, "kitchen", &[("w", 0.75), ("d", 0.52), ("h", 0.06)]),
    c("cooktop.electric", "Electric cooktop", Category3d::Appliance, "kitchen", &[("w", 0.75), ("d", 0.52), ("h", 0.01)]),
    c("hood", "Range hood", Category3d::Appliance, "kitchen", &[("w", 0.9), ("d", 0.5), ("h", 0.9)]),
    c("oven", "Built-in oven", Category3d::Appliance, "kitchen", &[("w", 0.6), ("d", 0.58), ("h", 0.6)]),
    c("range", "Freestanding range", Category3d::Appliance, "kitchen", &[("w", 0.76), ("d", 0.65), ("h", 0.92)]),
    c("refrigerator", "Refrigerator", Category3d::Appliance, "kitchen", &[("w", 0.9), ("d", 0.72), ("h", 1.8)]),
    c("dishwasher", "Dishwasher", Category3d::Appliance, "kitchen", &[("w", 0.6), ("d", 0.6), ("h", 0.86)]),
    c("microwave", "Microwave", Category3d::Appliance, "kitchen", &[("w", 0.5), ("d", 0.38), ("h", 0.3)]),
    // Bathroom
    c("toilet", "Toilet", Category3d::Fixture, "bathroom", &[("w", 0.38), ("d", 0.7), ("h", 0.8)]),
    c("bidet", "Bidet", Category3d::Fixture, "bathroom", &[("w", 0.36), ("d", 0.56), ("h", 0.4)]),
    c("vanity", "Vanity with basin and mirror", Category3d::Fixture, "bathroom", &[("w", 1.0), ("d", 0.5), ("h", 0.85), ("basins", 1.0), ("mirror_h", 0.84)]),
    c("basin", "Wall basin", Category3d::Fixture, "bathroom", &[("w", 0.55), ("d", 0.45), ("h", 0.85)]),
    c("shower", "Shower with glass screen", Category3d::Fixture, "bathroom", &[("w", 0.9), ("d", 1.2), ("h", 2.1), ("doors", 0.0)]),
    c("bathtub", "Freestanding bathtub", Category3d::Fixture, "bathroom", &[("w", 1.7), ("d", 0.78), ("h", 0.58)]),
    c("bathtub.builtin", "Built-in bathtub", Category3d::Fixture, "bathroom", &[("w", 1.7), ("d", 0.75), ("h", 0.55)]),
    c("urinal", "Urinal", Category3d::Fixture, "bathroom", &[("w", 0.36), ("d", 0.35), ("h", 0.65)]),
    c("towel.rail", "Heated towel rail", Category3d::Fixture, "bathroom", &[("w", 0.5), ("d", 0.1), ("h", 1.2)]),
    c("mirror", "Mirror", Category3d::Decoration, "bathroom", &[("w", 0.8), ("d", 0.03), ("h", 0.9)]),
    // Laundry and plant room
    c("washer", "Washing machine", Category3d::Appliance, "laundry", &[("w", 0.6), ("d", 0.62), ("h", 0.86)]),
    c("dryer", "Clothes dryer", Category3d::Appliance, "laundry", &[("w", 0.6), ("d", 0.62), ("h", 0.86)]),
    c("sink.laundry", "Laundry sink cabinet", Category3d::Fixture, "laundry", &[("w", 1.2), ("d", 0.6), ("h", 0.9)]),
    c("water.heater", "Wall water heater", Category3d::Appliance, "services", &[("w", 0.47), ("d", 0.3), ("h", 0.77)]),
    c("water.heater.tank", "Tank water heater", Category3d::Appliance, "services", &[("w", 0.55), ("d", 0.55), ("h", 1.5)]),
    c("furnace", "Furnace and air handler", Category3d::Appliance, "services", &[("w", 0.7), ("d", 0.75), ("h", 1.75)]),
    c("condenser", "Outdoor air conditioner", Category3d::Appliance, "services", &[("w", 0.9), ("d", 0.35), ("h", 0.8)]),
    c("panel.electrical", "Electrical panel", Category3d::Electrical, "services", &[("w", 0.4), ("d", 0.12), ("h", 0.75)]),
    c("meter.gas", "Gas meter", Category3d::Gas, "services", &[("w", 0.3), ("d", 0.2), ("h", 0.4)]),
    c("meter.electric", "Electric meter", Category3d::Electrical, "services", &[("w", 0.25), ("d", 0.15), ("h", 0.4)]),
    c("diffuser.supply", "Supply air diffuser", Category3d::SupplyAir, "services", &[("w", 0.3), ("d", 0.3), ("h", 0.05)]),
    c("grille.return", "Return air grille", Category3d::ReturnAir, "services", &[("w", 0.6), ("d", 0.6), ("h", 0.04)]),
    c("fan.exhaust", "Exhaust fan grille", Category3d::ExhaustAir, "services", &[("w", 0.3), ("d", 0.3), ("h", 0.05)]),
    c("receptacle", "Receptacle", Category3d::Electrical, "services", &[("w", 0.07), ("d", 0.02), ("h", 0.115)]),
    c("switch", "Light switch", Category3d::Electrical, "services", &[("w", 0.07), ("d", 0.02), ("h", 0.115)]),
    c("smoke.alarm", "Smoke and CO alarm", Category3d::Electrical, "services", &[("w", 0.13), ("d", 0.13), ("h", 0.04)]),
    c("shelf.steel", "Steel shelving", Category3d::Furniture, "services", &[("w", 1.0), ("d", 0.45), ("h", 1.9)]),
    // Lamps (they give light)
    c("lamp.downlight", "Recessed downlight", Category3d::Lighting, "lamps", &[("w", 0.1), ("d", 0.1), ("h", 0.03), ("power", 4.0), ("white", 0.0)]),
    c("lamp.pendant", "Pendant lamp", Category3d::Lighting, "lamps", &[("w", 0.3), ("d", 0.3), ("h", 1.2), ("power", 5.0), ("white", 0.0)]),
    c("lamp.chandelier", "Chandelier", Category3d::Lighting, "lamps", &[("w", 0.8), ("d", 0.8), ("h", 1.0), ("power", 15.0), ("white", 0.0)]),
    c("lamp.floor", "Floor lamp", Category3d::Lighting, "lamps", &[("w", 0.4), ("d", 0.4), ("h", 1.6), ("power", 3.0), ("white", 0.0)]),
    c("lamp.table", "Table lamp", Category3d::Lighting, "lamps", &[("w", 0.26), ("d", 0.26), ("h", 0.45), ("power", 2.0), ("white", 0.0)]),
    c("lamp.wall", "Wall lamp", Category3d::Lighting, "lamps", &[("w", 0.12), ("d", 0.15), ("h", 0.25), ("power", 2.5), ("white", 0.0)]),
    c("lamp.wall.outdoor", "Outdoor wall lamp", Category3d::Lighting, "lamps", &[("w", 0.1), ("d", 0.12), ("h", 0.25), ("power", 3.0), ("white", 0.0)]),
    c("lamp.linear", "Linear light", Category3d::Lighting, "lamps", &[("w", 1.2), ("d", 0.08), ("h", 0.06), ("power", 10.0), ("white", 1.0)]),
    c("lamp.ceiling", "Ceiling lamp", Category3d::Lighting, "lamps", &[("w", 0.4), ("d", 0.4), ("h", 0.1), ("power", 10.0), ("white", 0.0)]),
    c("lamp.street", "Street lamp", Category3d::Lighting, "lamps", &[("w", 0.4), ("d", 1.2), ("h", 5.0), ("power", 20.0), ("white", 1.0)]),
    c("lamp.street.tall", "Tall street lamp", Category3d::Lighting, "lamps", &[("w", 0.36), ("d", 2.6), ("h", 9.0), ("power", 60.0), ("white", 1.0)]),
    // Decoration
    c("rug", "Rug", Category3d::Decoration, "decoration", &[("w", 2.0), ("d", 3.0), ("h", 0.015)]),
    c("curtain", "Curtains", Category3d::Decoration, "decoration", &[("w", 2.4), ("d", 0.12), ("h", 2.5)]),
    c("blind", "Blind", Category3d::Decoration, "decoration", &[("w", 1.2), ("d", 0.07), ("h", 1.4), ("slats", 0.0)]),
    c("painting", "Framed picture", Category3d::Decoration, "decoration", &[("w", 0.7), ("d", 0.03), ("h", 0.9)]),
    c("picture", "Board for a picture", Category3d::Decoration, "decoration", &[("w", 1.2), ("d", 0.03), ("h", 0.8), ("frame", 0.02)]),
    c("vase", "Vase", Category3d::Decoration, "decoration", &[("w", 0.16), ("d", 0.16), ("h", 0.32)]),
    c("plant.indoor", "Potted plant", Category3d::Vegetation, "decoration", &[("w", 0.7), ("d", 0.7), ("h", 1.5)]),
    c("books", "Stack of books", Category3d::Decoration, "decoration", &[("w", 0.24), ("d", 0.17), ("h", 0.1)]),
    c("tableware", "Place setting", Category3d::Decoration, "decoration", &[("w", 0.45), ("d", 0.35), ("h", 0.03)]),
    // Outdoor
    c("lounger", "Sun lounger", Category3d::Furniture, "outdoor", &[("w", 0.68), ("d", 1.95), ("h", 0.75)]),
    c("sofa.outdoor", "Outdoor sofa", Category3d::Furniture, "outdoor", &[("w", 2.0), ("d", 0.85), ("h", 0.7)]),
    c("set.outdoor", "Outdoor dining set", Category3d::Furniture, "outdoor", &[("w", 0.95), ("d", 2.0), ("h", 0.74), ("seats", 6.0)]),
    c("grill", "Gas grill", Category3d::Appliance, "outdoor", &[("w", 1.3), ("d", 0.6), ("h", 1.15)]),
    c("umbrella", "Sunshade", Category3d::Furniture, "outdoor", &[("w", 2.7), ("d", 2.7), ("h", 2.5)]),
    c("pergola", "Pergola", Category3d::Structure, "outdoor", &[("w", 5.0), ("d", 3.0), ("h", 2.6)]),
    c("carport", "Carport", Category3d::Structure, "outdoor", &[("w", 3.4), ("d", 6.0), ("h", 2.6)]),
    c("pool", "Swimming pool", Category3d::Site, "outdoor", &[("w", 7.0), ("d", 3.2), ("h", 1.5)]),
    c("fence", "Fence", Category3d::Site, "outdoor", &[("w", 3.0), ("d", 0.05), ("h", 1.8)]),
    c("bench.outdoor", "Garden bench", Category3d::Furniture, "outdoor", &[("w", 1.5), ("d", 0.6), ("h", 0.85)]),
    c("bin", "Waste bin", Category3d::Site, "outdoor", &[("w", 0.55), ("d", 0.6), ("h", 1.05)]),
    // Vegetation, vehicles, people
    c("tree", "Broadleaf tree", Category3d::Vegetation, "vegetation", &[("w", 4.5), ("d", 4.5), ("h", 6.0), ("seed", 1.0)]),
    c("tree.conifer", "Conifer", Category3d::Vegetation, "vegetation", &[("w", 3.0), ("d", 3.0), ("h", 7.0), ("seed", 1.0)]),
    c("tree.palm", "Palm", Category3d::Vegetation, "vegetation", &[("w", 3.5), ("d", 3.5), ("h", 6.0), ("seed", 1.0)]),
    c("shrub", "Shrub", Category3d::Vegetation, "vegetation", &[("w", 0.9), ("d", 0.9), ("h", 0.9), ("seed", 1.0)]),
    c("hedge", "Hedge", Category3d::Vegetation, "vegetation", &[("w", 3.0), ("d", 0.6), ("h", 1.4), ("seed", 1.0)]),
    c("grass.tuft", "Ornamental grass", Category3d::Vegetation, "vegetation", &[("w", 0.6), ("d", 0.6), ("h", 0.7), ("seed", 1.0)]),
    c("car", "Car", Category3d::Vehicle, "vehicles", &[("w", 1.85), ("d", 4.6), ("h", 1.5), ("lights", 0.0)]),
    c("car.taxi", "Taxi", Category3d::Vehicle, "vehicles", &[("w", 1.85), ("d", 4.75), ("h", 1.62), ("lights", 0.0)]),
    c("car.van", "Delivery van", Category3d::Vehicle, "vehicles", &[("w", 2.0), ("d", 5.4), ("h", 2.4), ("lights", 0.0)]),
    c("bus.city", "City bus", Category3d::Vehicle, "vehicles", &[("w", 2.55), ("d", 12.0), ("h", 3.1), ("lights", 0.0)]),
    c("bicycle", "Bicycle", Category3d::Vehicle, "vehicles", &[("w", 0.6), ("d", 1.75), ("h", 1.05)]),
    // Street
    c("signal.traffic", "Traffic signal", Category3d::Site, "street", &[("w", 5.5), ("d", 0.6), ("h", 6.0), ("light", 1.0), ("mirror", 0.0)]),
    c("signal.pedestrian", "Pedestrian signal", Category3d::Site, "street", &[("w", 0.45), ("d", 0.42), ("h", 2.9), ("light", 1.0)]),
    c("hydrant", "Fire hydrant", Category3d::Site, "street", &[("w", 0.42), ("d", 0.38), ("h", 0.78)]),
    c("flagpole", "Flagpole with flag", Category3d::Site, "street", &[("w", 2.4), ("d", 0.4), ("h", 9.0), ("seed", 1.0)]),
    c("food.cart", "Food cart", Category3d::Furniture, "street", &[("w", 1.9), ("d", 1.5), ("h", 2.3)]),
    c("bench.street", "Street bench", Category3d::Furniture, "street", &[("w", 1.8), ("d", 0.62), ("h", 0.85)]),
    c("kiosk", "Newspaper kiosk", Category3d::Structure, "street", &[("w", 2.8), ("d", 2.2), ("h", 2.8), ("lights", 0.0)]),
    c("barrier", "Crowd barrier", Category3d::Site, "street", &[("w", 2.3), ("d", 0.55), ("h", 1.1)]),
    c("bollard", "Bollard", Category3d::Site, "street", &[("w", 0.2), ("d", 0.2), ("h", 0.95)]),
    c("person", "Person, standing", Category3d::Generic, "people", &[("w", 0.5), ("d", 0.35), ("h", 1.72), ("build", 0.0), ("hair", 0.0), ("coat", 0.0), ("bag", 0.0), ("mirror", 0.0)]),
    c("person.walking", "Person, walking", Category3d::Generic, "people", &[("w", 0.5), ("d", 0.9), ("h", 1.7), ("step", 0.0), ("build", 0.0), ("hair", 0.0), ("coat", 0.0), ("bag", 0.0), ("mirror", 0.0)]),
    c("person.sitting", "Person, sitting", Category3d::Generic, "people", &[("w", 0.5), ("d", 0.85), ("h", 1.33), ("build", 0.0), ("hair", 0.0), ("coat", 0.0), ("bag", 0.0), ("mirror", 0.0)]),
    c("person.phone", "Person with a telephone", Category3d::Generic, "people", &[("w", 0.5), ("d", 0.5), ("h", 1.71), ("build", 0.0), ("hair", 0.0), ("coat", 0.0), ("bag", 0.0), ("mirror", 0.0)]),
    c("person.talking", "Person, talking", Category3d::Generic, "people", &[("w", 0.6), ("d", 0.57), ("h", 1.71), ("build", 0.0), ("hair", 0.0), ("coat", 0.0), ("bag", 0.0), ("mirror", 0.0)]),
    c("person.child", "Child, standing", Category3d::Generic, "people", &[("w", 0.36), ("d", 0.25), ("h", 1.2), ("hair", 0.0), ("coat", 0.0), ("bag", 0.0), ("mirror", 0.0)]),
];
