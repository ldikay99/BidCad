//! Conversions between the engine's types and the protocol's. Engine to protocol is total;
//! protocol to engine validates (finite numbers, well-formed handles, caps) because what comes
//! from the client is untrusted.

use bidcad_engine as engine;
use bidcad_engine::doc::{Handle, Lineweight};
use bidcad_engine::geom::Vec2;

use crate::delta::*;
use crate::dto::*;
use crate::input::*;
use crate::limits;

/// Saturating `u64`/`usize` to `u32` for counters that reach TypeScript as numbers.
pub fn to_u32(n: impl TryInto<u32>) -> u32 {
    n.try_into().unwrap_or(u32::MAX)
}

pub fn hex(h: Handle) -> String {
    h.hex()
}

/// A handle from its hexadecimal form (1 to 16 digits).
pub fn handle(s: &str) -> Result<Handle, String> {
    let t = s.trim();
    if t.is_empty() || t.len() > 16 || !t.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("`{}` is not a handle (1 to 16 hexadecimal digits)", truncate(s)));
    }
    Handle::parse_hex(t).ok_or_else(|| format!("`{}` is not a handle", truncate(s)))
}

/// Handles from their hexadecimal forms, at most [`limits::MAX_HANDLES`].
pub fn handles(v: &[String]) -> Result<Vec<Handle>, String> {
    if v.len() > limits::MAX_HANDLES {
        return Err(format!("too many handles: {} (at most {})", v.len(), limits::MAX_HANDLES));
    }
    v.iter().map(|s| handle(s)).collect()
}

fn truncate(s: &str) -> String {
    s.chars().take(40).collect()
}

pub fn point(v: Vec2) -> Point {
    Point { x: v.x, y: v.y }
}

/// The in-place MTEXT edit as the UI places it (non-finite numbers, which JSON cannot carry,
/// become 0).
pub fn mtext_edit(m: &engine::doc::MText) -> MTextEdit {
    let f = |v: f64| if v.is_finite() { v } else { 0.0 };
    MTextEdit {
        at: Point { x: f(m.insert.x), y: f(m.insert.y) },
        width: f(m.width).max(0.0),
        text_height: f(m.height).max(0.0),
        rotation: f(m.rotation.to_degrees()),
        attachment: u32::from(m.attach.clamp(1, 9)),
        style: m.style.clone(),
        contents: m.contents.clone(),
    }
}

/// A finite point.
pub fn vec2(p: Point) -> Result<Vec2, String> {
    if p.is_finite() { Ok(Vec2::new(p.x, p.y)) } else { Err("coordinates must be finite numbers".into()) }
}

fn finite(v: f64, what: &str) -> Result<f64, String> {
    if v.is_finite() { Ok(v) } else { Err(format!("`{what}` must be a finite number")) }
}

impl From<engine::snap::SnapCurve> for SnapCurve {
    fn from(c: engine::snap::SnapCurve) -> Self {
        match c {
            engine::snap::SnapCurve::Circle { center, radius } => SnapCurve::Circle { center: point(center), radius },
            engine::snap::SnapCurve::Line { a, b } => SnapCurve::Line { a: point(a), b: point(b) },
        }
    }
}

impl TryFrom<SnapCurve> for engine::snap::SnapCurve {
    type Error = String;
    fn try_from(c: SnapCurve) -> Result<Self, String> {
        Ok(match c {
            SnapCurve::Circle { center, radius } => engine::snap::SnapCurve::Circle { center: vec2(center)?, radius: finite(radius, "radius")? },
            SnapCurve::Line { a, b } => engine::snap::SnapCurve::Line { a: vec2(a)?, b: vec2(b)? },
        })
    }
}

impl From<engine::snap::Deferred> for Deferred {
    fn from(d: engine::snap::Deferred) -> Self {
        Deferred { mode: d.mode, curve: d.curve.into(), at: point(d.at) }
    }
}

impl TryFrom<Deferred> for engine::snap::Deferred {
    type Error = String;
    fn try_from(d: Deferred) -> Result<Self, String> {
        Ok(engine::snap::Deferred { mode: d.mode, curve: d.curve.try_into()?, at: vec2(d.at)? })
    }
}

impl From<engine::Input> for Input {
    fn from(i: engine::Input) -> Self {
        match i {
            engine::Input::Point(p) => Input::Point(point(p)),
            engine::Input::Deferred(d) => Input::Deferred(d.into()),
            engine::Input::Keyword(k) => Input::Keyword(k),
            engine::Input::Text(t) => Input::Text(t),
            engine::Input::Pick(hs) => Input::Pick(hs.into_iter().map(hex).collect()),
            engine::Input::Enter => Input::Enter,
            engine::Input::Cancel => Input::Cancel,
        }
    }
}

impl TryFrom<Input> for engine::Input {
    type Error = String;
    fn try_from(i: Input) -> Result<Self, String> {
        let text = |t: String| {
            if t.len() > limits::MAX_TEXT_BYTES {
                Err(format!("text too long: {} bytes (at most {})", t.len(), limits::MAX_TEXT_BYTES))
            } else {
                Ok(t)
            }
        };
        Ok(match i {
            Input::Point(p) => engine::Input::Point(vec2(p)?),
            Input::Deferred(d) => engine::Input::Deferred(d.try_into()?),
            Input::Keyword(k) => engine::Input::Keyword(text(k)?),
            Input::Text(t) => engine::Input::Text(text(t)?),
            Input::Pick(hs) => engine::Input::Pick(handles(&hs)?),
            Input::Enter => engine::Input::Enter,
            Input::Cancel => engine::Input::Cancel,
        })
    }
}

impl From<engine::track::DynGripPart> for DynGripPart {
    fn from(p: engine::track::DynGripPart) -> Self {
        match p {
            engine::track::DynGripPart::Base => DynGripPart::Base,
            engine::track::DynGripPart::End => DynGripPart::End,
            engine::track::DynGripPart::At => DynGripPart::At,
        }
    }
}

impl From<DynGripPart> for engine::track::DynGripPart {
    fn from(p: DynGripPart) -> Self {
        match p {
            DynGripPart::Base => engine::track::DynGripPart::Base,
            DynGripPart::End => engine::track::DynGripPart::End,
            DynGripPart::At => engine::track::DynGripPart::At,
        }
    }
}

fn grip_ref((h, i): (Handle, usize)) -> GripRef {
    GripRef { handle: hex(h), index: to_u32(i) }
}

impl From<engine::track::Origin> for Origin {
    fn from(o: engine::track::Origin) -> Self {
        match o {
            engine::track::Origin::Command => Origin::Command,
            engine::track::Origin::Grip { hot } => Origin::Grip { hot: hot.into_iter().map(grip_ref).collect() },
            engine::track::Origin::DynGrip { handle, node, part } => Origin::DynGrip { handle: hex(handle), node, part: part.into() },
        }
    }
}

impl TryFrom<Origin> for engine::track::Origin {
    type Error = String;
    fn try_from(o: Origin) -> Result<Self, String> {
        Ok(match o {
            Origin::Command => engine::track::Origin::Command,
            Origin::Grip { hot } => {
                if hot.len() > limits::MAX_HANDLES {
                    return Err("too many grips".into());
                }
                let hot = hot
                    .into_iter()
                    .map(|g| Ok((handle(&g.handle)?, usize::try_from(g.index).map_err(|_| "grip index out of range".to_string())?)))
                    .collect::<Result<Vec<_>, String>>()?;
                engine::track::Origin::Grip { hot }
            }
            Origin::DynGrip { handle: h, node, part } => engine::track::Origin::DynGrip { handle: handle(&h)?, node, part: part.into() },
        })
    }
}

impl From<engine::Committed> for Committed {
    fn from(c: engine::Committed) -> Self {
        match c {
            engine::Committed::Execute { id, params, pickfirst, snapshot } => {
                Committed::Execute { id, params, pickfirst: pickfirst.into_iter().map(hex).collect(), snapshot }
            }
            engine::Committed::Interactive { name, pickfirst, inputs, origin, snapshot } => Committed::Interactive {
                name,
                pickfirst: pickfirst.into_iter().map(hex).collect(),
                inputs: inputs.into_iter().map(Input::from).collect(),
                origin: origin.into(),
                snapshot,
            },
        }
    }
}

impl TryFrom<Committed> for engine::Committed {
    type Error = String;
    fn try_from(c: Committed) -> Result<Self, String> {
        Ok(match c {
            Committed::Execute { id, params, pickfirst, snapshot } => {
                if id.len() > limits::MAX_TEXT_BYTES {
                    return Err("command id too long".into());
                }
                engine::Committed::Execute { id, params, pickfirst: handles(&pickfirst)?, snapshot }
            }
            Committed::Interactive { name, pickfirst, inputs, origin, snapshot } => {
                if name.len() > limits::MAX_TEXT_BYTES {
                    return Err("command name too long".into());
                }
                if inputs.len() > limits::MAX_RECORD_INPUTS {
                    return Err(format!("too many inputs: {} (at most {})", inputs.len(), limits::MAX_RECORD_INPUTS));
                }
                engine::Committed::Interactive {
                    name,
                    pickfirst: handles(&pickfirst)?,
                    inputs: inputs.into_iter().map(engine::Input::try_from).collect::<Result<_, _>>()?,
                    origin: origin.try_into()?,
                    snapshot,
                }
            }
        })
    }
}

impl From<engine::Accept> for Accept {
    fn from(a: engine::Accept) -> Self {
        Accept { point: a.point, number: a.number, text: a.text, select: a.select, enter: a.enter }
    }
}

impl From<engine::Picker> for Picker {
    fn from(p: engine::Picker) -> Self {
        match p {
            engine::Picker::HatchPattern(s) => Picker::HatchPattern(s),
        }
    }
}

impl From<engine::Prompt> for Prompt {
    fn from(p: engine::Prompt) -> Self {
        let picks_objects = p.picks_objects();
        Prompt {
            message: p.message,
            keywords: p.keywords,
            default: p.default,
            accept: p.accept.into(),
            base: p.base.map(point),
            deferred: p.deferred,
            corner: p.corner,
            grip: p.grip.map(grip_ref),
            picker: p.picker.map(Picker::from),
            raw: p.raw,
            distance: p.distance,
            picks_objects,
        }
    }
}

impl From<engine::CommandInfo> for CommandInfo {
    fn from(c: engine::CommandInfo) -> Self {
        CommandInfo {
            id: c.id.to_string(),
            label: c.label.to_string(),
            menu: c.menu.into_iter().map(str::to_string).collect(),
            shortcut: c.shortcut.map(str::to_string),
            aliases: c.aliases.into_iter().map(str::to_string).collect(),
            params: c.params.to_string(),
            interactive: c.interactive,
            enabled: c.enabled,
            disabled_reason: c.disabled_reason,
        }
    }
}

impl From<engine::TableRevisions> for TableRevisions {
    fn from(t: engine::TableRevisions) -> Self {
        TableRevisions { layers: to_u32(t.layers), styles: to_u32(t.styles), blocks: to_u32(t.blocks), layouts: to_u32(t.layouts) }
    }
}

impl From<engine::TableFlags> for TablesChanged {
    fn from(t: engine::TableFlags) -> Self {
        TablesChanged { layers: t.layers, styles: t.styles, blocks: t.blocks, layouts: t.layouts }
    }
}

impl From<engine::DocSummary> for DocSummary {
    fn from(d: engine::DocSummary) -> Self {
        DocSummary {
            index: to_u32(d.index),
            uid: d.uid.to_string(),
            title: d.title,
            path: d.path,
            dirty: d.dirty,
            revision: to_u32(d.revision),
            layout: match d.space {
                engine::doc::Space::Model => None,
                engine::doc::Space::Paper(name) => Some(name),
            },
            block_editor: d.block_editor,
            entities: to_u32(d.entities),
            tables: d.tables.into(),
        }
    }
}

impl From<engine::doc::color::Color> for ColorInfo {
    fn from(c: engine::doc::color::Color) -> Self {
        use engine::doc::color::Color;
        match c {
            Color::ByLayer => ColorInfo::ByLayer,
            Color::ByBlock => ColorInfo::ByBlock,
            Color::Index(i) => ColorInfo::Index(i),
            Color::True(rgb) => ColorInfo::Rgb(format!("#{:02x}{:02x}{:02x}", rgb.0, rgb.1, rgb.2)),
        }
    }
}

/// A lineweight as one number: hundredths of a millimetre, or -1 ByLayer, -2 ByBlock, -3 Default.
pub fn lineweight(l: Lineweight) -> i16 {
    l.to_dxf()
}

impl From<&engine::Settings> for DraftingSettings {
    fn from(s: &engine::Settings) -> Self {
        DraftingSettings {
            osmode: s.osmode,
            orthomode: s.orthomode,
            polarmode: s.polarmode,
            gridmode: s.gridmode,
            snapmode: s.snapmode,
            dynmode: s.dynmode,
            lwdisplay: s.lwdisplay,
            otrack: s.otrack,
            isodraft: s.isodraft,
            qpmode: s.qpmode,
            selection_cycling: s.selection_cycling,
            transparency_display: s.transparency_display,
            pickfirst: s.pickfirst,
            pickadd: s.pickadd,
            dynpi_cartesian: s.dynpi_cartesian,
            dynpi_absolute: s.dynpi_absolute,
            dynprompt: s.dynprompt,
            pickbox: s.pickbox,
            aperture: s.aperture,
            gripsize: s.gripsize,
            cursorsize: s.cursorsize,
        }
    }
}

impl From<DxfVersion> for engine::cmd::file::Version {
    fn from(v: DxfVersion) -> Self {
        use engine::cmd::file::Version;
        match v {
            DxfVersion::R2000 => Version::R2000,
            DxfVersion::R2004 => Version::R2004,
            DxfVersion::R2007 => Version::R2007,
            DxfVersion::R2010 => Version::R2010,
            DxfVersion::R2013 => Version::R2013,
            DxfVersion::R2018 => Version::R2018,
        }
    }
}

/// The status-bar cursor from a snap result and the raw position.
pub fn cursor(world: Vec2, s: &engine::snap::tracking::CursorSnap) -> Cursor {
    Cursor {
        world: point(world),
        snapped: point(s.point),
        snap: s.snap.as_ref().map(|h| SnapInfo { point: point(h.point), mode: h.mode, name: h.name.to_string() }),
        tracking: s.track.is_some(),
        wait: s.wait,
        track: None,
        grip: None,
        cycling: false,
        point3d: None,
        hovered: None,
        hand: None,
        handle: None,
        picture: None,
    }
}

/// An engine error as the UI sees it.
pub fn error(e: &engine::EngineError) -> ErrorInfo {
    use engine::EngineError as E;
    let (code, command, reason) = match e {
        E::UnknownCommand(c) => (ErrorCode::UnknownCommand, Some(c.clone()), None),
        E::Disabled(c, _) => (ErrorCode::Disabled, Some(c.clone()), None),
        // The command cannot do it in this state (no comparison yet, nothing selected): like a
        // disabled command, with the reason as the message.
        E::Refused { cmd, .. } => (ErrorCode::Disabled, Some(cmd.clone()), None),
        E::BadParams { cmd, .. } => (ErrorCode::BadParams, Some(cmd.clone()), None),
        E::NoDocument => (ErrorCode::NoDocument, None, None),
        E::FileRead { cmd, code, .. } => (ErrorCode::Io, Some(cmd.clone()), code.clone()),
        E::Reasoned { reason, error: e } => return error(e).with_reason(*reason),
        E::Cancelled(c) => (ErrorCode::Cancelled, Some(c.clone()), None),
        E::Other(_) => (ErrorCode::Other, None, None),
        E::Internal(c, _) => (ErrorCode::Internal, Some(c.clone()), None),
    };
    ErrorInfo { code, message: e.to_string(), command, reason }
}
