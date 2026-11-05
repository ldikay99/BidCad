//! Plot style table files in the industry-standard table format: colour-dependent (`.ctb`) and
//! named (`.stb`) tables, compressed (the binary form desktop drafting programs save) or as
//! the readable text inside it.
//!
//! Written clean-room from public format knowledge, never from another program's files or code.
//! The binary form is a short ASCII header line naming the format version and the table kind
//! (`…CTBVER1…` or `…STBVER1…`) and the codec (`pmzlibcodec`), three little-endian `u32`s (a
//! checksum, the length of the text and the length of the compressed data), then the text as a
//! zlib stream. The text is `key=value` lines and `key{ … }` blocks:
//!
//! ```text
//! description="…"
//! aci_table_available=TRUE        (TRUE: colour-dependent; FALSE: named)
//! scale_factor=1.0
//! apply_factor=FALSE
//! custom_lineweight_display_units=0
//! aci_table{ 0="Color_1" … }      (colour-dependent tables only)
//! plot_style{
//!  0{ name="Color_1" description="" color=… color_policy=… physical_pen_number=0
//!     virtual_pen_number=0 screen=100 linepattern_size=0.5 linetype=31
//!     adaptive_linetype=TRUE lineweight=0 fill_style=73 end_style=4 join_style=5 }
//!  …
//! }
//! custom_lineweight_values{ 0=0.0 1=0.05 … }
//! ```
//!
//! Colours are signed 32-bit values: the low 24 bits are the RGB colour; `0xC3FFFFFF` and `-1`
//! mean "use the object's colour" (white itself is written `0xC2FFFFFF`). The colour policy's
//! bit 1 is dithering and bit 2 grayscale. Linetypes are an index into a fixed list of 31
//! pattern names (31 = the object's linetype); lineweights are a 1-based index into
//! `custom_lineweight_values` (millimetres; 0 = the object's lineweight). End styles are 0 butt,
//! 1 square, 2 round, 3 diamond, 4 object; join styles 0 miter, 1 bevel, 2 round, 3 diamond,
//! 5 object; fill styles 64 solid to 72 vertical bars, 73 object.
//!
//! Values BidCad does not model are kept in the style's or table's `extra` and written back.
//! Known gaps (the format cannot hold them, or BidCad rebuilds them): a linetype override that
//! is not one of the format's 31 names is written as "use object linetype"
//! ([`binary_losses`] lists them); `localized_name` and `mode_color` are rebuilt from the name
//! and colour; the lineweight list is rebuilt from the lineweights the styles use (the widths
//! printed are unchanged); colour-policy bits other than dithering and grayscale are kept.
//!
//! Hostile files: the input is capped at [`MAX_TABLE_FILE`] bytes, the decompressed text at
//! [`MAX_DECOMPRESSED`] bytes, blocks nest at most [`MAX_DEPTH`] deep and a file holds at most
//! [`MAX_ENTRIES`] values; a malformed file is an error, never a panic.

use std::collections::BTreeMap;

use bidcad_color::Rgb;

use crate::plotstyle::{CTB_STYLES, EndStyle, FillStyle, JoinStyle, MAX_NAMED_STYLES, MAX_TABLE_FILE, PlotStyle, PlotStyleKind, PlotStyleTable};

/// Largest decompressed table text we accept, in bytes.
pub const MAX_DECOMPRESSED: usize = 8 << 20;
/// Deepest block nesting we accept (real tables nest two deep).
pub const MAX_DEPTH: usize = 8;
/// Most `key=value` entries a table file may hold.
pub const MAX_ENTRIES: usize = 200_000;
/// Most lines a quoted value may span.
const MAX_VALUE_LINES: usize = 64;
/// Most lineweight values in a table's list.
const MAX_LINEWEIGHTS: usize = 255;

/// Header of a compressed colour-dependent table.
const CTB_HEADER: &[u8] = b"PIAFILEVERSION_2.0,CTBVER1,compress\r\npmzlibcodec";
/// Header of a compressed named table.
const STB_HEADER: &[u8] = b"PIAFILEVERSION_2.0,STBVER1,compress\r\npmzlibcodec";
const HEADER_PREFIX: &[u8] = b"PIAFILEVERSION_";
const CODEC: &[u8] = b"pmzlibcodec";

/// Colour value meaning "use the object's colour".
const OBJECT_COLOR: i32 = -1_006_632_961; // 0xC3FFFFFF
/// White, written apart from the object-colour value.
const WHITE: i32 = -1_023_410_177; // 0xC2FFFFFF
/// Linetype index meaning "use the object's linetype".
const OBJECT_LINETYPE: i64 = 31;

/// The linetype names of the format, by index, with the BidCad linetype each one plots with
/// when we have it (`None`: the name itself, which keeps the object's linetype if the drawing
/// has no such linetype).
const LINETYPES: [(&str, Option<&str>); 31] = [
    ("Solid", Some("Continuous")),
    ("Dashed", Some("DASHED")),
    ("Dotted", Some("DOT")),
    ("Dash Dot", Some("DASHDOT")),
    ("Short Dash", None),
    ("Medium Dash", None),
    ("Long Dash", None),
    ("Short Dash X2", None),
    ("Medium Dash X2", None),
    ("Long Dash X2", None),
    ("Medium Long Dash", None),
    ("Medium Dash Short Dash Short Dash", None),
    ("Long Dash Short Dash", None),
    ("Long Dash Dot Dot", None),
    ("Long Dash Dot", None),
    ("Medium Dash Dot Short Dash Dot", None),
    ("Sparse Dot", None),
    ("ISO Dash", None),
    ("ISO Dash Space", None),
    ("ISO Long Dash Dot", None),
    ("ISO Long Dash Double Dot", None),
    ("ISO Long Dash Triple Dot", None),
    ("ISO Dot", None),
    ("ISO Long Dash Short Dash", None),
    ("ISO Long Dash Double Short Dash", None),
    ("ISO Dash Dot", None),
    ("ISO Double Dash Dot", None),
    ("ISO Dash Double Dot", None),
    ("ISO Double Dash Double Dot", None),
    ("ISO Dash Triple Dot", None),
    ("ISO Double Dash Triple Dot", None),
];

/// The usual lineweight list (mm) a new table carries.
const STANDARD_LINEWEIGHTS: [f64; 27] = [
    0.0, 0.05, 0.09, 0.10, 0.13, 0.15, 0.18, 0.20, 0.25, 0.30, 0.35, 0.40, 0.45, 0.50, 0.53, 0.60, 0.65, 0.70, 0.80, 0.90, 1.00, 1.06, 1.20, 1.40,
    1.58, 2.00, 2.11,
];

/// Style keys the reader and writer handle themselves (never kept in `extra`).
const STYLE_KEYS: &[&str] = &[
    "name",
    "localized_name",
    "description",
    "color",
    "mode_color",
    "color_policy",
    "physical_pen_number",
    "virtual_pen_number",
    "screen",
    "linepattern_size",
    "linetype",
    "adaptive_linetype",
    "lineweight",
    "fill_style",
    "end_style",
    "join_style",
];
/// Table keys the reader and writer handle themselves.
const TABLE_KEYS: &[&str] = &[
    "description",
    "aci_table_available",
    "scale_factor",
    "apply_factor",
    "custom_lineweight_display_units",
    "aci_table",
    "plot_style",
    "custom_lineweight_values",
];
/// The `extra` key holding colour-policy bits other than dithering and grayscale.
const POLICY_BITS: &str = "color_policy_bits";

/// Why a table file could not be read.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum PlotStyleFileError {
    #[error("the plot style table file is too large ({0} bytes)")]
    TooLarge(usize),
    #[error("not a plot style table: {0}")]
    NotATable(String),
    #[error("the plot style table file is damaged: {0}")]
    Damaged(String),
}

type FileResult<T> = std::result::Result<T, PlotStyleFileError>;

/// The forms a table file comes in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableFileFormat {
    /// The compressed industry-standard form (`.ctb` / `.stb` as saved by drafting programs).
    Binary,
    /// The readable text inside the compressed form.
    Text,
    /// BidCad's own JSON ([`PlotStyleTable::to_file_text`]).
    Json,
}

impl TableFileFormat {
    /// Parse `binary`, `text` or `json` (any case).
    pub fn parse(s: &str) -> Option<TableFileFormat> {
        match s.trim().to_ascii_lowercase().as_str() {
            "binary" | "ctb" | "stb" | "compressed" => Some(TableFileFormat::Binary),
            "text" | "txt" => Some(TableFileFormat::Text),
            "json" => Some(TableFileFormat::Json),
            _ => None,
        }
    }
}

/// Which form `bytes` are in (`None`: not a table file we recognise).
pub fn detect_format(bytes: &[u8]) -> Option<TableFileFormat> {
    if bytes.starts_with(HEADER_PREFIX) {
        return Some(TableFileFormat::Binary);
    }
    let first = bytes.iter().find(|b| !b.is_ascii_whitespace() && **b != 0xEF && **b != 0xBB && **b != 0xBF)?;
    if *first == b'{' {
        return Some(TableFileFormat::Json);
    }
    let head = String::from_utf8_lossy(bytes.get(..bytes.len().min(4096)).unwrap_or_default()).to_ascii_lowercase();
    (head.contains("plot_style") || head.contains("aci_table_available") || head.trim_start().starts_with("description="))
        .then_some(TableFileFormat::Text)
}

/// The table kind a file name's extension implies.
fn kind_from_name(name: &str) -> Option<PlotStyleKind> {
    let n = name.trim().to_ascii_lowercase();
    if n.ends_with(".ctb") {
        Some(PlotStyleKind::ColorDependent)
    } else if n.ends_with(".stb") {
        Some(PlotStyleKind::Named)
    } else {
        None
    }
}

/// The last component of a path (`a/b\c.ctb` → `c.ctb`).
fn base_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path).trim()
}

/// Read a table file in any of its forms ([`TableFileFormat`]); `file_name` names the table
/// (its last path component) and, by its extension, says the kind when the file does not.
pub fn read_table_file(bytes: &[u8], file_name: &str) -> FileResult<PlotStyleTable> {
    if bytes.len() > MAX_TABLE_FILE {
        return Err(PlotStyleFileError::TooLarge(bytes.len()));
    }
    let name = base_name(file_name);
    let mut t = match detect_format(bytes) {
        Some(TableFileFormat::Binary) => {
            let (text, kind) = decompress(bytes)?;
            parse_text(&text, kind.or_else(|| kind_from_name(name)))?
        }
        Some(TableFileFormat::Text) => parse_text(&decode_text(bytes), kind_from_name(name))?,
        Some(TableFileFormat::Json) => {
            let text = String::from_utf8_lossy(bytes);
            PlotStyleTable::from_file_text(text.trim_start_matches('\u{feff}')).map_err(PlotStyleFileError::NotATable)?
        }
        None => return Err(PlotStyleFileError::NotATable("the file is not a plot style table in a format BidCad reads".into())),
    };
    if !name.is_empty() && (t.name.is_empty() || kind_from_name(name).is_some()) {
        t.name = name.chars().take(255).collect();
    }
    Ok(t.sanitized())
}

/// The text inside a compressed table, and the kind its header names.
fn decompress(bytes: &[u8]) -> FileResult<(String, Option<PlotStyleKind>)> {
    let window = bytes.get(..bytes.len().min(128)).unwrap_or_default();
    let codec_at = window
        .windows(CODEC.len())
        .position(|w| w == CODEC)
        .ok_or_else(|| PlotStyleFileError::NotATable("the header names no compression codec BidCad reads".into()))?;
    let head = String::from_utf8_lossy(window.get(..codec_at).unwrap_or_default()).to_ascii_uppercase();
    let kind = if head.contains("CTBVER") {
        Some(PlotStyleKind::ColorDependent)
    } else if head.contains("STBVER") {
        Some(PlotStyleKind::Named)
    } else if head.contains("PC3VER") || head.contains("PMPVER") {
        return Err(PlotStyleFileError::NotATable("this is a plotter configuration file, not a plot style table".into()));
    } else {
        None
    };
    let body_at = codec_at.checked_add(CODEC.len()).ok_or_else(|| PlotStyleFileError::Damaged("bad header".into()))?;
    let fields =
        bytes.get(body_at..body_at.saturating_add(12)).ok_or_else(|| PlotStyleFileError::Damaged("the file ends inside its header".into()))?;
    let u32_at = |i: usize| fields.get(i..i + 4).and_then(|b| <[u8; 4]>::try_from(b).ok()).map(u32::from_le_bytes).unwrap_or(0);
    let declared_text = usize::try_from(u32_at(4)).unwrap_or(usize::MAX);
    let declared_data = usize::try_from(u32_at(8)).unwrap_or(usize::MAX);
    if declared_text > MAX_DECOMPRESSED {
        return Err(PlotStyleFileError::TooLarge(declared_text));
    }
    let data = bytes.get(body_at + 12..).unwrap_or_default();
    // A declared length past the end is taken as "to the end": the stream says where it stops.
    let data = data.get(..declared_data.min(data.len())).unwrap_or(data);
    let limit = if declared_text > 0 { declared_text.saturating_add(1).min(MAX_DECOMPRESSED) } else { MAX_DECOMPRESSED };
    let text = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(data, limit).map_err(|e| match e.status {
        miniz_oxide::inflate::TINFLStatus::HasMoreOutput => PlotStyleFileError::TooLarge(limit),
        _ => PlotStyleFileError::Damaged("the compressed table could not be read".into()),
    })?;
    Ok((decode_text(&text), kind))
}

/// Table text as a string: UTF-8 when valid, else one character per byte (Latin-1); trailing
/// NULs dropped.
fn decode_text(bytes: &[u8]) -> String {
    let end = bytes.iter().rposition(|b| *b != 0).map_or(0, |i| i + 1);
    let bytes = bytes.get(..end).unwrap_or_default();
    match std::str::from_utf8(bytes) {
        Ok(s) => s.trim_start_matches('\u{feff}').to_string(),
        Err(_) => bytes.iter().map(|b| char::from(*b)).collect(),
    }
}

// ---------- text form: a tree of values and blocks ----------

#[derive(Clone, Debug, PartialEq)]
enum Node {
    /// The raw value text, quotes included.
    Value(String),
    Block(Vec<(String, Node)>),
}

/// Parse the text form into its entries (lenient about unknown lines and missing closing
/// braces, strict about size and depth).
fn parse_tree(text: &str) -> FileResult<Vec<(String, Node)>> {
    let mut stack: Vec<(String, Vec<(String, Node)>)> = vec![(String::new(), Vec::new())];
    let mut entries = 0usize;
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if line == "}" {
            if stack.len() > 1
                && let Some((key, items)) = stack.pop()
                && let Some((_, parent)) = stack.last_mut()
            {
                parent.push((key, Node::Block(items)));
            }
            continue;
        }
        entries += 1;
        if entries > MAX_ENTRIES {
            return Err(PlotStyleFileError::TooLarge(text.len()));
        }
        if let Some(key) = line.strip_suffix('{') {
            if stack.len() > MAX_DEPTH {
                return Err(PlotStyleFileError::Damaged(format!("blocks nest more than {MAX_DEPTH} deep")));
            }
            stack.push((key.trim().to_string(), Vec::new()));
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let mut value = value.trim().to_string();
        // A quoted value may continue on the next lines until its closing quote.
        if value.starts_with('"') && (value.len() < 2 || !value.ends_with('"')) {
            for _ in 0..MAX_VALUE_LINES {
                let Some(more) = lines.next() else { break };
                value.push('\n');
                value.push_str(more.trim_end());
                if more.trim_end().ends_with('"') {
                    break;
                }
            }
        }
        if let Some((_, items)) = stack.last_mut() {
            items.push((key.trim().to_string(), Node::Value(value)));
        }
    }
    // Close blocks the file left open.
    while stack.len() > 1 {
        if let Some((key, items)) = stack.pop()
            && let Some((_, parent)) = stack.last_mut()
        {
            parent.push((key, Node::Block(items)));
        }
    }
    Ok(stack.pop().map(|(_, items)| items).unwrap_or_default())
}

/// A value without its surrounding quotes.
fn unquote(v: &str) -> String {
    let v = v.trim();
    v.strip_prefix('"').map(|r| r.strip_suffix('"').unwrap_or(r)).unwrap_or(v).to_string()
}

fn int(v: &str) -> Option<i64> {
    let v = unquote(v);
    let v = v.trim();
    v.parse::<i64>().ok().or_else(|| v.parse::<f64>().ok().filter(|f| f.is_finite() && f.abs() < 1e15).map(|f| f.round() as i64))
}

fn float(v: &str) -> Option<f64> {
    unquote(v).trim().parse::<f64>().ok().filter(|f| f.is_finite())
}

fn boolean(v: &str) -> Option<bool> {
    match unquote(v).trim().to_ascii_uppercase().as_str() {
        "TRUE" | "1" => Some(true),
        "FALSE" | "0" => Some(false),
        _ => None,
    }
}

fn value_of<'a>(items: &'a [(String, Node)], key: &str) -> Option<&'a str> {
    items.iter().find_map(|(k, n)| match n {
        Node::Value(v) if k.eq_ignore_ascii_case(key) => Some(v.as_str()),
        _ => None,
    })
}

fn block_of<'a>(items: &'a [(String, Node)], key: &str) -> Option<&'a [(String, Node)]> {
    items.iter().find_map(|(k, n)| match n {
        Node::Block(b) if k.eq_ignore_ascii_case(key) => Some(b.as_slice()),
        _ => None,
    })
}

/// The entries of a block keyed by index (`0`, `1`, …), in index order; entries with other
/// keys are skipped.
fn indexed(items: &[(String, Node)]) -> Vec<(u32, &Node)> {
    let mut v: Vec<(u32, &Node)> = items.iter().filter_map(|(k, n)| Some((k.trim().parse::<u32>().ok()?, n))).collect();
    v.sort_by_key(|(i, _)| *i);
    v.dedup_by_key(|(i, _)| *i);
    v
}

/// A colour value: `None` for the object's colour.
fn color_value(v: i64) -> Option<Rgb> {
    let v = i32::try_from(v).ok().or_else(|| u32::try_from(v).ok().map(|u| u as i32))?;
    if v == OBJECT_COLOR || v == -1 {
        return None;
    }
    let u = v as u32;
    Some(Rgb(((u >> 16) & 0xFF) as u8, ((u >> 8) & 0xFF) as u8, (u & 0xFF) as u8))
}

fn color_code(c: Option<Rgb>) -> i32 {
    match c {
        None => OBJECT_COLOR,
        Some(Rgb(255, 255, 255)) => WHITE,
        Some(Rgb(r, g, b)) => (0xC300_0000u32 | (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)) as i32,
    }
}

fn end_style(v: i64) -> EndStyle {
    match v {
        0 => EndStyle::Butt,
        1 => EndStyle::Square,
        2 => EndStyle::Round,
        3 => EndStyle::Diamond,
        _ => EndStyle::Object,
    }
}

fn end_code(e: EndStyle) -> i64 {
    match e {
        EndStyle::Butt => 0,
        EndStyle::Square => 1,
        EndStyle::Round => 2,
        EndStyle::Diamond => 3,
        EndStyle::Object => 4,
    }
}

fn join_style(v: i64) -> JoinStyle {
    match v {
        0 => JoinStyle::Miter,
        1 => JoinStyle::Bevel,
        2 => JoinStyle::Round,
        3 => JoinStyle::Diamond,
        _ => JoinStyle::Object,
    }
}

fn join_code(j: JoinStyle) -> i64 {
    match j {
        JoinStyle::Miter => 0,
        JoinStyle::Bevel => 1,
        JoinStyle::Round => 2,
        JoinStyle::Diamond => 3,
        JoinStyle::Object => 5,
    }
}

const FILLS: [FillStyle; 9] = [
    FillStyle::Solid,
    FillStyle::Checkerboard,
    FillStyle::Crosshatch,
    FillStyle::Diamonds,
    FillStyle::HorizontalBars,
    FillStyle::SlantLeft,
    FillStyle::SlantRight,
    FillStyle::SquareDots,
    FillStyle::VerticalBars,
];

fn fill_style(v: i64) -> FillStyle {
    v.checked_sub(64).and_then(|i| usize::try_from(i).ok()).and_then(|i| FILLS.get(i).copied()).unwrap_or(FillStyle::Object)
}

fn fill_code(f: FillStyle) -> i64 {
    FILLS.iter().position(|x| *x == f).and_then(|i| i64::try_from(i).ok()).map_or(73, |i| 64 + i)
}

/// The linetype name a format index stands for (`None`: the object's linetype).
fn linetype_name(i: i64) -> Option<String> {
    let (label, ours) = usize::try_from(i).ok().and_then(|i| LINETYPES.get(i))?;
    Some(ours.unwrap_or(label).to_string())
}

/// The format index of a linetype override (`None`: the format has no such linetype).
fn linetype_code(name: &str) -> Option<i64> {
    let n = name.trim();
    if n.eq_ignore_ascii_case("solid") || n.eq_ignore_ascii_case("continuous") {
        return Some(0);
    }
    LINETYPES
        .iter()
        .position(|(label, ours)| label.eq_ignore_ascii_case(n) || ours.is_some_and(|o| o.eq_ignore_ascii_case(n)))
        .and_then(|i| i64::try_from(i).ok())
}

/// Parse the text form into a table (not yet sanitized). `hint` gives the kind when the text
/// does not say.
fn parse_text(text: &str, hint: Option<PlotStyleKind>) -> FileResult<PlotStyleTable> {
    let tree = parse_tree(text)?;
    let styles_block = block_of(&tree, "plot_style").ok_or_else(|| PlotStyleFileError::NotATable("the file has no plot styles".into()))?;
    let lineweights: Vec<f64> = block_of(&tree, "custom_lineweight_values")
        .map(|b| {
            indexed(b).into_iter().take(MAX_LINEWEIGHTS).map(|(_, n)| if let Node::Value(v) = n { float(v).unwrap_or(0.0) } else { 0.0 }).collect()
        })
        .unwrap_or_else(|| STANDARD_LINEWEIGHTS.to_vec());
    let kind = match value_of(&tree, "aci_table_available").and_then(boolean) {
        Some(true) => PlotStyleKind::ColorDependent,
        Some(false) => PlotStyleKind::Named,
        None => hint.unwrap_or(PlotStyleKind::ColorDependent),
    };
    let cap = if kind == PlotStyleKind::ColorDependent { CTB_STYLES } else { MAX_NAMED_STYLES };
    let mut styles = Vec::new();
    for (_, node) in indexed(styles_block).into_iter().take(cap) {
        let Node::Block(items) = node else { continue };
        styles.push(parse_style(items, &lineweights));
    }
    let mut extra = BTreeMap::new();
    for (k, n) in &tree {
        if let Node::Value(v) = n
            && !TABLE_KEYS.iter().any(|x| x.eq_ignore_ascii_case(k))
        {
            extra.insert(k.clone(), v.clone());
        }
    }
    if let Some(units) = value_of(&tree, "custom_lineweight_display_units").filter(|v| v.trim() != "0") {
        extra.insert("custom_lineweight_display_units".into(), units.to_string());
    }
    Ok(PlotStyleTable {
        name: String::new(),
        description: value_of(&tree, "description").map(unquote).unwrap_or_default(),
        kind,
        styles,
        scale_factor: value_of(&tree, "scale_factor").and_then(float).unwrap_or(1.0),
        apply_factor: value_of(&tree, "apply_factor").and_then(boolean).unwrap_or(false),
        extra,
    })
}

fn parse_style(items: &[(String, Node)], lineweights: &[f64]) -> PlotStyle {
    let get = |k: &str| value_of(items, k);
    let mut s = PlotStyle::object(&get("name").map(unquote).unwrap_or_default());
    s.description = get("description").map(unquote).unwrap_or_default();
    s.color = get("color").and_then(int).and_then(color_value);
    let policy = get("color_policy").and_then(int).unwrap_or(1);
    s.dither = policy & 1 != 0;
    s.grayscale = policy & 2 != 0;
    let other_bits = policy & !3;
    s.pen = get("physical_pen_number").and_then(int).and_then(|n| u16::try_from(n.clamp(0, 32)).ok()).unwrap_or(0);
    s.virtual_pen = get("virtual_pen_number").and_then(int).and_then(|n| u16::try_from(n.clamp(0, 255)).ok()).unwrap_or(0);
    s.screening = get("screen").and_then(int).and_then(|n| u8::try_from(n.clamp(0, 100)).ok()).unwrap_or(100);
    s.linetype = get("linetype").and_then(int).filter(|i| *i != OBJECT_LINETYPE).and_then(linetype_name);
    s.adaptive = get("adaptive_linetype").and_then(boolean).unwrap_or(true);
    s.lineweight = get("lineweight")
        .and_then(int)
        .filter(|i| *i > 0)
        .and_then(|i| usize::try_from(i - 1).ok())
        .and_then(|i| lineweights.get(i))
        .map(|mm| (mm.clamp(0.0, 2.11) * 100.0).round() as u16);
    s.fill = get("fill_style").and_then(int).map_or(FillStyle::Object, fill_style);
    s.end = get("end_style").and_then(int).map_or(EndStyle::Object, end_style);
    s.join = get("join_style").and_then(int).map_or(JoinStyle::Object, join_style);
    for (k, n) in items {
        if let Node::Value(v) = n
            && !STYLE_KEYS.iter().any(|x| x.eq_ignore_ascii_case(k))
        {
            s.extra.insert(k.clone(), v.clone());
        }
    }
    if let Some(size) = get("linepattern_size").filter(|v| float(v) != Some(0.5)) {
        s.extra.insert("linepattern_size".into(), size.to_string());
    }
    if other_bits != 0 {
        s.extra.insert(POLICY_BITS.into(), other_bits.to_string());
    }
    s
}

// ---------- writing ----------

/// A string value as the format writes it: quoted, without quotes or line breaks inside.
fn quoted(s: &str) -> String {
    let clean: String = s
        .chars()
        .map(|c| {
            if c == '"' {
                '\''
            } else if c == '\n' || c == '\r' {
                ' '
            } else {
                c
            }
        })
        .collect();
    format!("\"{clean}\"")
}

fn bool_text(b: bool) -> &'static str {
    if b { "TRUE" } else { "FALSE" }
}

/// A real number with at least one decimal (`1.0`, `0.25`).
fn real(v: f64) -> String {
    let v = if v.is_finite() { v } else { 0.0 };
    if v.fract() == 0.0 && v.abs() < 1e15 { format!("{v:.1}") } else { format!("{v}") }
}

/// The lineweight list a table writes: the usual list plus any other widths its styles use.
fn lineweight_list(t: &PlotStyleTable) -> Vec<u16> {
    let mut list: Vec<u16> = STANDARD_LINEWEIGHTS.iter().map(|mm| (mm * 100.0).round() as u16).collect();
    for w in t.styles.iter().filter_map(|s| s.lineweight) {
        if !list.contains(&w) && list.len() < MAX_LINEWEIGHTS {
            list.push(w);
        }
    }
    list
}

/// The readable text form of a table.
pub fn write_table_text(t: &PlotStyleTable) -> String {
    use std::fmt::Write as _;
    let t = t.clone().sanitized();
    let mut s = String::new();
    let _ = writeln!(s, "description={}", quoted(&t.description));
    let _ = writeln!(s, "aci_table_available={}", bool_text(t.is_color_dependent()));
    let _ = writeln!(s, "scale_factor={}", real(t.scale_factor));
    let _ = writeln!(s, "apply_factor={}", bool_text(t.apply_factor));
    let units = t.extra.get("custom_lineweight_display_units").map_or("0", String::as_str);
    let _ = writeln!(s, "custom_lineweight_display_units={units}");
    for (k, v) in t.extra.iter().filter(|(k, _)| !TABLE_KEYS.iter().any(|x| x.eq_ignore_ascii_case(k))) {
        let _ = writeln!(s, "{k}={v}");
    }
    if t.is_color_dependent() {
        s.push_str("aci_table{\n");
        for (i, st) in t.styles.iter().enumerate() {
            let _ = writeln!(s, " {i}={}", quoted(&st.name));
        }
        s.push_str("}\n");
    }
    let weights = lineweight_list(&t);
    s.push_str("plot_style{\n");
    for (i, st) in t.styles.iter().enumerate() {
        let color = color_code(st.color);
        let policy = i64::from(st.dither) | if st.grayscale { 2 } else { 0 } | st.extra.get(POLICY_BITS).and_then(|v| int(v)).unwrap_or(0) & !3;
        let linetype = st.linetype.as_deref().and_then(linetype_code).unwrap_or(OBJECT_LINETYPE);
        let lineweight = st.lineweight.and_then(|w| weights.iter().position(|x| *x == w)).map_or(0, |i| i + 1);
        let pattern = st.extra.get("linepattern_size").cloned().unwrap_or_else(|| "0.5".into());
        let _ = writeln!(s, " {i}{{");
        let _ = writeln!(s, "  name={}", quoted(&st.name));
        let _ = writeln!(s, "  localized_name={}", quoted(&st.name));
        let _ = writeln!(s, "  description={}", quoted(&st.description));
        let _ = writeln!(s, "  color={color}");
        let _ = writeln!(s, "  mode_color={color}");
        let _ = writeln!(s, "  color_policy={policy}");
        let _ = writeln!(s, "  physical_pen_number={}", st.pen);
        let _ = writeln!(s, "  virtual_pen_number={}", st.virtual_pen);
        let _ = writeln!(s, "  screen={}", st.screening.min(100));
        let _ = writeln!(s, "  linepattern_size={pattern}");
        let _ = writeln!(s, "  linetype={linetype}");
        let _ = writeln!(s, "  adaptive_linetype={}", bool_text(st.adaptive));
        let _ = writeln!(s, "  lineweight={lineweight}");
        let _ = writeln!(s, "  fill_style={}", fill_code(st.fill));
        let _ = writeln!(s, "  end_style={}", end_code(st.end));
        let _ = writeln!(s, "  join_style={}", join_code(st.join));
        for (k, v) in st.extra.iter().filter(|(k, _)| k.as_str() != POLICY_BITS && !STYLE_KEYS.iter().any(|x| x.eq_ignore_ascii_case(k))) {
            let _ = writeln!(s, "  {k}={v}");
        }
        s.push_str(" }\n");
    }
    s.push_str("}\n");
    s.push_str("custom_lineweight_values{\n");
    for (i, w) in weights.iter().enumerate() {
        let _ = writeln!(s, " {i}={}", real(f64::from(*w) / 100.0));
    }
    s.push_str("}\n");
    s
}

/// Adler-32 checksum (RFC 1950).
fn adler32(data: &[u8]) -> u32 {
    const MOD: u32 = 65_521;
    let (mut a, mut b) = (1u32, 0u32);
    for chunk in data.chunks(5552) {
        for byte in chunk {
            a += u32::from(*byte);
            b += a;
        }
        a %= MOD;
        b %= MOD;
    }
    (b << 16) | a
}

/// The compressed (binary) form of a table, as `.ctb` / `.stb` files are saved.
pub fn write_table_binary(t: &PlotStyleTable) -> Vec<u8> {
    let text = write_table_text(t);
    let data = miniz_oxide::deflate::compress_to_vec_zlib(text.as_bytes(), 9);
    let header = if t.is_color_dependent() { CTB_HEADER } else { STB_HEADER };
    let mut out = Vec::with_capacity(header.len() + 12 + data.len());
    out.extend_from_slice(header);
    out.extend_from_slice(&adler32(&data).to_le_bytes());
    out.extend_from_slice(&u32::try_from(text.len()).unwrap_or(u32::MAX).to_le_bytes());
    out.extend_from_slice(&u32::try_from(data.len()).unwrap_or(u32::MAX).to_le_bytes());
    out.extend_from_slice(&data);
    out
}

/// What the table-file format cannot hold of `t` (one line per style), empty when it is
/// written without loss.
pub fn binary_losses(t: &PlotStyleTable) -> Vec<String> {
    t.styles
        .iter()
        .filter_map(|s| {
            let lt = s.linetype.as_deref()?;
            linetype_code(lt)
                .is_none()
                .then(|| format!("{}: linetype `{lt}` is not one the table format names; it is saved as the object's linetype", s.name))
        })
        .collect()
}

/// A table written in `format`.
pub fn write_table_file(t: &PlotStyleTable, format: TableFileFormat) -> Vec<u8> {
    match format {
        TableFileFormat::Binary => write_table_binary(t),
        TableFileFormat::Text => write_table_text(t).into_bytes(),
        TableFileFormat::Json => t.to_file_text().into_bytes(),
    }
}

#[cfg(test)]
#[path = "plotstyle_file_tests.rs"]
mod tests;
