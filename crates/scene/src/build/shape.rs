//! From a shape's definition to solids, in metres.

use bidcad_doc::{BoolOp, LoftSection3d, MAX_SHAPE_DEPTH, MeshData3d, Placed3d, Profile3d, Shape3d};
use bidcad_geom::{Mat4, PolyVertex, Vec2, Vec3};
use bidcad_mesh::{LoftSection, Op, Outline, SweepPath, TriMesh};

use super::body::{Body, CREASE, Finish, Part, Uv, text};
use super::{Res, front, letters, mat, path, railing, roof, run, stair, wall};
use crate::components;

/// What the evaluators need to know besides the definition.
#[derive(Clone, Copy)]
pub(crate) struct Eval<'a> {
    /// Metres per unit of the definition.
    pub k: f64,
    /// Largest distance between curves and their straight pieces, metres.
    pub tol: f64,
    /// How the wall meets its neighbours.
    pub joints: Option<&'a super::joints::Ends>,
    /// How the roof rests on the walls below it.
    pub gables: Option<&'a [roof::Gable]>,
    /// Direction of the pattern on horizontal faces, when the object says so.
    pub pattern: Option<f64>,
    /// Fittings between this run and others.
    pub fittings: &'a [super::fittings::Fitting],
    /// Finished joinery to share between walls. Without it a wall brings its doors and windows
    /// as solids, which can be cut and stretched.
    pub pieces: Option<&'a super::opening::Store>,
}

/// Most tools of one boolean and most shapes of one definition.
const MAX_TOOLS: usize = 20_000;

/// The solids of a shape. Lights and cameras have none.
pub(crate) fn evaluate(shape: &Shape3d, e: &Eval) -> Res<Body> {
    let mut budget = MAX_TOOLS;
    shape_at(shape, e, 0, &mut budget)
}

fn shape_at(shape: &Shape3d, e: &Eval, depth: usize, budget: &mut usize) -> Res<Body> {
    let k = e.k;
    let size = |v: f64, what: &str| path::length(v, k, what);
    let positive = |v: f64, what: &str| if v == 0.0 { Ok(0.0) } else { path::length(v, k, what) };
    let one = |m: bidcad_mesh::Result<TriMesh>| m.map(|m| Body::solid(m, Part::body())).map_err(text);
    match shape {
        Shape3d::Box { size: s } => {
            let s = Vec3::new(size(s.x, "size in x")?, size(s.y, "size in y")?, size(s.z, "size in z")?);
            let m = bidcad_mesh::cuboid(s).map_err(text)?;
            Ok(Body::solid(m, Part::body().uv(grain(s, e.pattern))))
        }
        Shape3d::Wedge { size: s } => one(bidcad_mesh::wedge(Vec3::new(size(s.x, "size in x")?, size(s.y, "size in y")?, size(s.z, "size in z")?))),
        Shape3d::Cylinder { radius, top_radius, height } => {
            let (r, t) = (positive(*radius, "radius")?, positive(*top_radius, "top radius")?);
            one(bidcad_mesh::cylinder(r, t, size(*height, "height")?, e.tol))
        }
        Shape3d::Pyramid { sides, radius, top_radius, height } => {
            let (r, t) = (positive(*radius, "radius")?, positive(*top_radius, "top radius")?);
            one(bidcad_mesh::pyramid(*sides, r, t, size(*height, "height")?))
        }
        Shape3d::Sphere { radius } => one(bidcad_mesh::sphere(size(*radius, "radius")?, e.tol)),
        Shape3d::Torus { radius, tube } => one(bidcad_mesh::torus(size(*radius, "radius")?, size(*tube, "radius of the tube")?, e.tol)),
        Shape3d::Extrude { profile, height, taper } => {
            let o = outline(profile, k, e.tol)?;
            let floor = long_side(o.outer());
            let m = bidcad_mesh::extrude(&o, height * k, *taper).map_err(text)?;
            Ok(Body::solid(m, Part::body().uv(Uv::Floor(e.pattern.unwrap_or(floor)))))
        }
        Shape3d::Revolve { profile, angle } => one(bidcad_mesh::revolve(&outline(profile, k, e.tol)?, *angle, e.tol)),
        Shape3d::Sweep { profile, path, closed, corner } => {
            let mut p = SweepPath::new(points(path, k)?).rounded(corner * k);
            p.closed = *closed;
            one(bidcad_mesh::sweep(&outline(profile, k, e.tol)?, &p, e.tol))
        }
        Shape3d::Loft { sections, ruled } => {
            if sections.len() > 1000 {
                return Err("The loft has too many sections.".into());
            }
            let s: Vec<LoftSection> = sections.iter().map(|s| section(s, k, e.tol)).collect::<Res<_>>()?;
            one(bidcad_mesh::loft(&s, *ruled, e.tol))
        }
        Shape3d::Mesh { mesh } => Ok(Body::solid(triangles(mesh, k)?, Part::body())),
        Shape3d::Boolean { op, base, tools } => {
            if depth >= MAX_SHAPE_DEPTH {
                return Err(format!("Shapes may be nested at most {MAX_SHAPE_DEPTH} deep."));
            }
            boolean(*op, base, tools, e, depth, budget)
        }
        Shape3d::Wall { .. } => wall::evaluate(shape, e),
        Shape3d::Slab { profile, thickness } => {
            let o = outline(profile, k, e.tol)?;
            let t = size(*thickness, "thickness")?;
            let m = bidcad_mesh::extrude(&o, -t, 0.0).map_err(text)?;
            Ok(Body::solid(m, Part::body().uv(Uv::Floor(e.pattern.unwrap_or_else(|| long_side(o.outer()))))))
        }
        Shape3d::Roof { .. } => roof::evaluate(shape, e),
        Shape3d::Stair { .. } => stair::evaluate(shape, e),
        Shape3d::Railing { path, height, glass } => railing::evaluate(&points(path, k)?, size(*height, "height")?, *glass, e.tol),
        Shape3d::Run { path, size, corner } => run::evaluate(&points(path, k)?, *size * k, corner * k, e.fittings, e.tol),
        Shape3d::Component { id, params } => built(id, params, k).and_then(assembled),
        Shape3d::Text { .. } => letters::evaluate(shape, e),
        Shape3d::Building { rule } => front::evaluate(rule, e),
        Shape3d::Light { .. } | Shape3d::Camera { .. } | Shape3d::Tour { .. } => {
            if depth == 0 {
                Ok(Body::default())
            } else {
                Err("Lights and cameras cannot be combined with solids.".into())
            }
        }
    }
}

/// Grain of a plain block: along its longest side when it is a board or a post.
fn grain(s: Vec3, pattern: Option<f64>) -> Uv {
    if let Some(a) = pattern {
        return Uv::Floor(a);
    }
    let mut v = [(s.x, mat::X), (s.y, mat::Y), (s.z, mat::Z)];
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    match v {
        // A post, a beam or a board: much longer than wide, and not a wall or a floor.
        [(a, d), (b, _), _] if a > b * 2.5 && b < 0.45 => Uv::Along(d),
        _ if s.x > s.y => Uv::Floor(0.0),
        _ => Uv::World,
    }
}

/// Direction of the longest side of a room or terrace, for the planks of its floor.
pub(crate) fn long_side(outer: &[Vec2]) -> f64 {
    // The best rectangle around the outline is parallel to one of its sides.
    let mut best = (f64::INFINITY, 0.0);
    let step = outer.len().div_ceil(500).max(1);
    for (i, a) in outer.iter().enumerate().step_by(step) {
        let Some(b) = outer.get((i + 1) % outer.len()) else { continue };
        let d = (*b - *a).normalized();
        if a.dist(*b) < 1e-9 {
            continue;
        }
        let far = Vec2::new(f64::MAX, f64::MAX);
        let (mut lo, mut hi) = (far, -far);
        for p in outer {
            let q = Vec2::new(p.dot(d), p.dot(d.perp()));
            (lo, hi) = (lo.min(q), hi.max(q));
        }
        let s = hi - lo;
        let area = s.x * s.y;
        if area < best.0 * (1.0 - 1e-9) {
            let along = if s.x >= s.y { d } else { d.perp() };
            best = (area, along.angle());
        }
    }
    best.1
}

pub(crate) fn scaled(v: &[PolyVertex], k: f64) -> Vec<PolyVertex> {
    v.iter().map(|v| PolyVertex { p: v.p * k, ..*v }).collect()
}

pub(crate) fn outline(p: &Profile3d, k: f64, tol: f64) -> Res<Outline> {
    let holes: Vec<Vec<PolyVertex>> = p.holes.iter().map(|h| scaled(h, k)).collect();
    Outline::new(&scaled(&p.outer, k), &holes, tol).map_err(text)
}

fn section(s: &LoftSection3d, k: f64, tol: f64) -> Res<LoftSection> {
    Ok(LoftSection { outline: Outline::new(&scaled(&s.outline, k), &[], tol).map_err(text)?, placement: placed(&s.placement, k)? })
}

/// A placement whose positions are in units of the definition, in metres.
fn placed(m: &Mat4, k: f64) -> Res<Mat4> {
    let mut m = *m;
    for r in &mut m.m[..3] {
        r[3] *= k;
    }
    if mat::is_usable(&m) { Ok(m) } else { Err("The placement of a shape is not usable: it must not flatten the shape.".into()) }
}

/// Points of a path in space, in metres.
pub(crate) fn points(p: &[Vec3], k: f64) -> Res<Vec<Vec3>> {
    if p.len() > 100_000 {
        return Err("The path has too many points.".into());
    }
    let out: Vec<Vec3> = p.iter().map(|p| *p * k).collect();
    if out.iter().all(|p| [p.x, p.y, p.z].iter().all(|v| bidcad_geom::in_range(*v))) {
        Ok(out)
    } else {
        Err("The path has points that are not finite or too far away.".into())
    }
}

/// An imported mesh as a kernel mesh.
pub(crate) fn triangles(m: &MeshData3d, k: f64) -> Res<TriMesh> {
    if m.triangles.is_empty() {
        return Err("The mesh has no triangles.".into());
    }
    let points = m.points.iter().map(|[x, y, z]| Vec3::new(f64::from(*x), f64::from(*y), f64::from(*z)) * k).collect();
    TriMesh::from_triangles(points, m.triangles.clone(), 0).map_err(text)
}

/// The parts of a component as one object.
pub(crate) fn assembled(built: components::Built) -> Res<Body> {
    let mut out = Body { movers: built.movers, ..Body::default() };
    let mut leaves: Vec<Body> = vec![Body::default(); built.pieces.len()];
    for p in built.parts {
        let mut part = Part::new(p.name, Finish::Named(p.material));
        part.crease = if (0.0..=std::f64::consts::PI).contains(&p.crease) { p.crease } else { CREASE };
        let to = p.piece.and_then(|i| leaves.get_mut(i)).unwrap_or(&mut out);
        let n = to.part(part);
        to.add(p.mesh, n);
    }
    for (leaf, piece) in leaves.into_iter().zip(built.pieces) {
        out.hang_at(leaf, piece.steps, piece.place)?;
    }
    Ok(out)
}

/// A component of the library with its lengths in metres.
pub(crate) fn built(id: &str, params: &std::collections::BTreeMap<String, f64>, k: f64) -> Res<components::Built> {
    components::build(id, &metres(params, k))
}

/// The shape that `shape` is a scaled or mirrored copy of, and what turns it into this one
/// ([`components::alike`]): objects that differ only in that are evaluated, kept and written once. `k`:
/// metres per unit of the shape.
pub fn alike(shape: &Shape3d, k: f64) -> Option<(Shape3d, Mat4)> {
    let Shape3d::Component { id, params } = shape else { return None };
    let (same, by) = components::alike(id, &metres(params, k))?;
    // The numbers as they are in the drawing, not in metres.
    let params = params.iter().filter(|(n, _)| same.contains_key(*n)).map(|(n, v)| (n.clone(), *v)).collect();
    Some((Shape3d::Component { id: id.clone(), params }, by))
}

pub(crate) fn metres(params: &std::collections::BTreeMap<String, f64>, k: f64) -> std::collections::BTreeMap<String, f64> {
    params.iter().map(|(n, v)| (n.clone(), if components::Component::is_length(n) { v * k } else { *v })).collect()
}

fn boolean(op: BoolOp, base: &Placed3d, tools: &[Placed3d], e: &Eval, depth: usize, budget: &mut usize) -> Res<Body> {
    *budget = budget.checked_sub(tools.len() + 1).ok_or_else(|| format!("The object is made of more than {MAX_TOOLS} shapes."))?;
    // Joints with other walls belong to whole walls, not to pieces of other objects.
    let inner = Eval { joints: None, gables: None, fittings: &[], pieces: None, ..*e };
    let mut get = |p: &Placed3d| -> Res<Body> {
        let mut b = shape_at(&p.shape, &inner, depth + 1, budget)?;
        let m = placed(&p.placement, e.k)?;
        if m != Mat4::IDENTITY {
            b.transform(&m)?;
        }
        Ok(b)
    };
    let mut body = get(base)?;
    let mut cutters: Vec<Body> = Vec::with_capacity(tools.len());
    for t in tools {
        cutters.push(get(t)?);
    }
    combine(op, &mut body, cutters)?;
    Ok(body)
}

/// Combines objects made of several solids.
pub(crate) fn combine(op: BoolOp, body: &mut Body, tools: Vec<Body>) -> Res<()> {
    match op {
        BoolOp::Union => {
            for t in tools {
                body.append(t)?;
            }
            let mut solids = std::mem::take(&mut body.solids).into_iter();
            if let Some(first) = solids.next() {
                let rest: Vec<TriMesh> = solids.collect();
                body.solids = vec![if rest.is_empty() { first } else { bidcad_mesh::boolean(Op::Union, &first, &rest).map_err(text)? }];
            }
            Ok(())
        }
        BoolOp::Subtract => {
            let tools: Vec<TriMesh> = tools.into_iter().flat_map(|t| t.solids).collect();
            cut(body, &tools)
        }
        BoolOp::Intersect => {
            for t in &tools {
                // Solids of one tool are one region of space.
                let whole = match t.solids.as_slice() {
                    [one] => one.clone(),
                    [first, rest @ ..] => bidcad_mesh::boolean(Op::Union, first, rest).map_err(text)?,
                    [] => TriMesh::default(),
                };
                keep_faces(body, |s| bidcad_mesh::intersect(s, &whole))?;
            }
            Ok(())
        }
    }
}

/// Takes the tools out of every solid of the body.
pub(crate) fn cut(body: &mut Body, tools: &[TriMesh]) -> Res<()> {
    let boxes: Vec<_> = tools.iter().map(TriMesh::bounds).collect();
    keep_faces(body, |s| {
        let near = s.bounds().is_some_and(|b| boxes.iter().flatten().any(|t| overlap(b, *t)));
        if near { bidcad_mesh::boolean(Op::Subtract, s, tools) } else { Ok(s.clone()) }
    })
}

fn overlap(a: (Vec3, Vec3), b: (Vec3, Vec3)) -> bool {
    a.0.x <= b.1.x && b.0.x <= a.1.x && a.0.y <= b.1.y && b.0.y <= a.1.y && a.0.z <= b.1.z && b.0.z <= a.1.z
}

/// Replaces every solid by `f` of it. New faces belong to the part "core" of the solid if it has
/// one, or to its largest part.
fn keep_faces(body: &mut Body, f: impl Fn(&TriMesh) -> bidcad_mesh::Result<TriMesh>) -> Res<()> {
    const NEW: u16 = u16::MAX;
    for s in &mut body.solids {
        let own = s.parts();
        let mut sizes = vec![0.0; body.parts.len()];
        for (i, p) in s.part.iter().enumerate() {
            if let (Some(a), Some([x, y, z])) = (sizes.get_mut(usize::from(*p)), s.triangle(i)) {
                *a += (y - x).cross(z - x).len();
            }
        }
        let core = own.iter().copied().find(|p| body.parts.get(usize::from(*p)).is_some_and(|p| p.name == "core"));
        let largest =
            own.iter().copied().max_by(|a, b| sizes.get(usize::from(*a)).unwrap_or(&0.0).total_cmp(sizes.get(usize::from(*b)).unwrap_or(&0.0)));
        // Tools bring their own numbers; shift the body's out of their way.
        let mut mine = s.clone();
        for p in &mut mine.part {
            *p = NEW - 1 - (*p).min(MAX_OWN);
        }
        let mut out = f(&mine).map_err(text)?;
        let new = core.or(largest).unwrap_or(0);
        for p in &mut out.part {
            *p = if *p >= NEW - 1 - MAX_OWN { NEW - 1 - *p } else { new };
        }
        *s = out;
    }
    body.solids.retain(|s| !s.is_empty());
    Ok(())
}

/// Highest part number of a body that can be combined. Tools keep numbers below the shifted range.
const MAX_OWN: u16 = 30_000;
