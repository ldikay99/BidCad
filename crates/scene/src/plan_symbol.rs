//! How 3D objects look in the ordinary 2D plan.
//!
//! The plan is cut 1.2 m above the foot of each object, as construction drawings are. Walls and
//! columns that reach higher are filled, and walls that meet run into each other without a line
//! between them. Doors get their leaf and swing, windows their frame and glass, stairs an arrow
//! that points up and a break line; large pipes and ducts are two lines, small ones a single
//! line. Whatever has no symbol of its own is drawn as it looks from above. Things that hang
//! higher than the cut, such as wall cabinets and roofs, are dashed.
//!
//! [`PlanSymbols`] serves one drawing. What takes time (walls that meet, furniture seen from
//! above) is remembered between drawings and builds, so a house is drawn again at once.

mod draw;
mod joinery;
mod parts;
mod runs;
mod top;
mod walls;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};

use bidcad_doc::{Category3d, Drawing, Entity, EntityKind, EntityStore, Layer, Model3d, Shape3d};
use bidcad_geom::{Bounds2, Mat3, Vec2, Vec3};

pub use parts::mesh_box;
pub use top::{SymbolLater, outlines_first};

use crate::build::context::upright;
use crate::build::{Res, mat, metres_per_unit};

/// Height of the cut above the foot of an object, metres.
const CUT: f64 = 1.2;
/// Things that hang between the cut and this height above the floor are over people's heads.
const OVERHEAD: f64 = 2.6;
/// Largest distance between curves and their straight pieces, metres.
const TOL: f64 = 0.0005;

/// What a line of a symbol stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PlanPen {
    /// Outline of what the plan cuts: the lineweight of the object.
    Cut,
    /// Edges that show below the cut: the lineweight of the object.
    Main,
    /// Treads, swings, glass: half of the lineweight.
    Fine,
    /// Above the cut: dashes as long as [`DASH`].
    Dashed,
}

/// Length of a dash and of the space after it, metres.
pub const DASH: (f64, f64) = (0.12, 0.06);

#[derive(Clone, Debug, PartialEq)]
pub struct PlanLine {
    pub points: Vec<Vec2>,
    pub pen: PlanPen,
}

/// The symbol of an object, in drawing units and the coordinates of the space or block that the
/// object is in.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlanSymbol {
    pub lines: Vec<PlanLine>,
    /// Areas that are cut, three points for every triangle.
    pub fills: Vec<Vec2>,
    /// Cameras and lights: a help on the screen that is not plotted.
    pub screen_only: bool,
}

/// How much of an object can be told on the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shows {
    /// Every line of its symbol.
    All,
    /// Where it is and how large: it is outside the view for now.
    Outline,
    /// A dot: it is as small as a pixel or two.
    Dot,
}

/// The symbols of one drawing's 3D objects.
pub struct PlanSymbols<'a> {
    d: &'a Drawing,
    /// Metres per drawing unit.
    unit: f64,
    /// Finished floors, metres.
    floors: Vec<f64>,
    /// By address of the space or block.
    joined: Mutex<HashMap<usize, (EntityStore, Arc<Joined>)>>,
}

/// The symbol of an object by itself.
pub fn plan_symbol(d: &Drawing, m: &Model3d) -> PlanSymbol {
    Arc::unwrap_or_clone(PlanSymbols::new(d).symbol(m, None))
}

impl<'a> PlanSymbols<'a> {
    pub fn new(d: &'a Drawing) -> PlanSymbols<'a> {
        let unit = metres_per_unit(d);
        let mut floors: Vec<f64> = d.scene3d.levels.iter().map(|l| l.elevation * unit).filter(|z| z.is_finite()).collect();
        floors.sort_unstable_by(f64::total_cmp);
        PlanSymbols { d, unit, floors, joined: Mutex::default() }
    }

    /// Metres per drawing unit.
    pub fn unit(&self) -> f64 {
        self.unit
    }

    /// The symbol of an object. `among`: the entities it stands with, whose walls and runs it may
    /// meet; an object that is not one of them (a preview) is drawn by itself.
    pub fn symbol(&self, m: &Model3d, among: Option<&EntityStore>) -> Arc<PlanSymbol> {
        self.symbol_as(m, among, &|_| Shows::All).0
    }

    /// The symbol of an object as far as it can be seen. `shows` is asked about the area it
    /// covers (drawing units), and only for objects whose symbol takes time to work out: those
    /// that need no more are drawn as their outline. Returns also how it was drawn.
    pub fn symbol_as(&self, m: &Model3d, among: Option<&EntityStore>, shows: &dyn Fn(&Bounds2) -> Shows) -> (Arc<PlanSymbol>, Shows) {
        if let (true, Some(store)) = (joins(m), among)
            && let Some(s) = self.joined(store).symbols.get(&address(m))
        {
            return (s.clone(), Shows::All);
        }
        let mut how = Shows::All;
        let mut s = self.alone(m, shows, &mut how);
        s.lines.retain(|l| l.points.len() > 1 && l.points.iter().all(|p| p.is_finite()));
        if !s.fills.iter().all(|p| p.is_finite()) {
            s.fills.clear();
        }
        if s.lines.is_empty() {
            s = parts::fallback(m, self.unit, how == Shows::Dot);
        }
        s.transform(&Mat3::scale(1.0 / self.unit, 1.0 / self.unit));
        (Arc::new(s), how)
    }

    /// In metres; nothing for an object that only shows as an outline (`how`).
    fn alone(&self, m: &Model3d, shows: &dyn Fn(&Bounds2) -> Shows, how: &mut Shows) -> PlanSymbol {
        let k = self.unit;
        if !mat::is_usable(&m.placement) {
            return PlanSymbol::default();
        }
        match &m.shape {
            Shape3d::Wall { .. } => {
                if let Some(s) = walls::symbols(&[m], k).into_iter().next().flatten() {
                    return s;
                }
            }
            Shape3d::Run { .. } => return runs::symbols(&[m], k).into_iter().next().unwrap_or_default(),
            Shape3d::Light { .. } | Shape3d::Camera { .. } => return parts::glyph(m, k),
            Shape3d::Tour { stops, closed, .. } => return parts::tour(stops, *closed, m, k),
            _ => {}
        }
        let own = upright(&m.placement, k).and_then(|at| {
            let (mut s, low) = parts::symbol(m, k * at.scale).ok()?;
            s.transform(&at.plan);
            Some((s, at.z + low))
        });
        let own = own.or_else(|| {
            if let Some(b) = parts::covered(m, k) {
                *how = shows(&b);
            }
            if *how == Shows::All { top::symbol(m, k).ok() } else { None }
        });
        let Some((mut s, low)) = own else { return PlanSymbol::default() };
        if self.hangs(m.category, low) {
            s.lines.iter_mut().for_each(|l| l.pen = PlanPen::Dashed);
        }
        s
    }

    /// Whether something with its lowest point at `low` (metres) hangs above the cut of its
    /// storey.
    fn hangs(&self, c: Category3d, low: f64) -> bool {
        use Category3d::{Appliance, Decoration, Fixture, Furniture, Generic};
        let i = self.floors.partition_point(|f| *f <= low + 0.05);
        let floor = i.checked_sub(1).and_then(|i| self.floors.get(i)).copied().unwrap_or(0.0);
        matches!(c, Appliance | Decoration | Fixture | Furniture | Generic) && low - floor > CUT + 1e-6 && low - floor < OVERHEAD
    }

    fn joined(&self, store: &EntityStore) -> Arc<Joined> {
        let mut known = self.joined.lock().unwrap_or_else(PoisonError::into_inner);
        let at = std::ptr::from_ref(store).addr();
        if let Some((_, j)) = known.get(&at).filter(|(s, _)| s.same_as(store)) {
            return j.clone();
        }
        let j = Joined::get(self.d, store, self.unit);
        known.insert(at, (store.clone(), j.clone()));
        j
    }
}

fn address(m: &Model3d) -> usize {
    std::ptr::from_ref(m).addr()
}

/// Whether the symbol of an object depends on what stands around it: walls run into each other,
/// and so do pipes and ducts.
pub fn joins(m: &Model3d) -> bool {
    matches!(m.shape, Shape3d::Wall { .. } | Shape3d::Run { .. })
}

/// Whether walls or runs differ between two states of a space, so that the symbols of those that
/// did not change may still look different.
pub fn joins_changed(a: &EntityStore, b: &EntityStore) -> bool {
    if a.same_as(b) {
        return false;
    }
    let known: HashSet<usize> = a.chunk_slices().map(|(k, _)| k).collect();
    let kept: HashSet<usize> = b.chunk_slices().map(|(k, _)| k).filter(|k| known.contains(k)).collect();
    // `kept` chunks are the same entities as long as both stores are alive.
    let list = |s: &EntityStore| -> Vec<usize> {
        let edited = s.chunk_slices().filter(|(k, _)| !kept.contains(k)).flat_map(|(_, e)| e);
        let mut v: Vec<usize> = edited.filter(|e| joining(e).is_some()).map(|e| Arc::as_ptr(e).addr()).collect();
        v.sort_unstable();
        v
    };
    list(a) != list(b)
}

fn joining(e: &Entity) -> Option<&Model3d> {
    match &e.kind {
        EntityKind::Model3d(m) if joins(m) => Some(m),
        _ => None,
    }
}

/// The walls and runs of a space or block, which depend on each other.
struct Joined {
    /// What it was made from. The entities stay alive with it, so their addresses stay theirs.
    parts: Vec<Arc<Entity>>,
    unit: f64,
    /// By address of the object.
    symbols: HashMap<usize, Arc<PlanSymbol>>,
}

/// The last of them, latest first.
static JOINED: Mutex<Vec<Arc<Joined>>> = Mutex::new(Vec::new());
const MAX_JOINED: usize = 12;

impl Joined {
    fn get(d: &Drawing, store: &EntityStore, unit: f64) -> Arc<Joined> {
        let shown = |e: &Entity| e.common.visible && !d.is_hidden_object(e.handle) && d.layer(&e.common.layer).is_none_or(Layer::visible);
        let parts: Vec<Arc<Entity>> = store.iter().filter(|e| joining(e).is_some() && shown(e)).cloned().collect();
        let list = || JOINED.lock().unwrap_or_else(PoisonError::into_inner);
        {
            let mut list = list();
            let same = |j: &Arc<Joined>| j.unit == unit && j.parts.len() == parts.len() && j.parts.iter().zip(&parts).all(|(a, b)| Arc::ptr_eq(a, b));
            if let Some(i) = list.iter().position(same) {
                let j = list.remove(i);
                list.insert(0, j.clone());
                return j;
            }
        }
        let (walls, runs): (Vec<&Model3d>, Vec<&Model3d>) =
            parts.iter().filter_map(|e| joining(e)).partition(|m| matches!(m.shape, Shape3d::Wall { .. }));
        let back = Mat3::scale(1.0 / unit, 1.0 / unit);
        let symbols = walls
            .iter()
            .zip(walls::symbols(&walls, unit))
            .chain(runs.iter().zip(runs::symbols(&runs, unit).into_iter().map(Some)))
            .filter_map(|(m, s)| {
                let mut s = s.filter(|s| !s.lines.is_empty())?;
                s.transform(&back);
                Some((address(m), Arc::new(s)))
            })
            .collect();
        let j = Arc::new(Joined { parts, unit, symbols });
        let mut list = list();
        list.insert(0, j.clone());
        list.truncate(MAX_JOINED);
        j
    }
}

/// Lengths in metres of a list of points in any unit.
fn metres(p: &[Vec3], k: f64) -> Res<Vec<Vec3>> {
    crate::build::shape::points(p, k)
}
