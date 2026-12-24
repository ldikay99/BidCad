//! Names as they appear in drawings: layers, blocks, rooms, storeys, sizes and levels.
//!
//! Drawings come in every language, so the tables hold English, Spanish, French, German,
//! Portuguese and Italian words as input data. They are compared after [`fold`]: lower case,
//! accents removed.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

use bidcad_doc::OpeningKind;

use super::{LayerRole, RoomKind};

/// Lower case, accents removed, everything that is not a letter or a digit turned into a space.
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars().flat_map(char::to_lowercase) {
        let plain = match c {
            'a'..='z' | '0'..='9' => {
                out.push(c);
                continue;
            }
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => "a",
            'ç' => "c",
            'é' | 'è' | 'ê' | 'ë' => "e",
            'í' | 'ì' | 'î' | 'ï' => "i",
            'ñ' => "n",
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ø' => "o",
            'ú' | 'ù' | 'û' | 'ü' => "u",
            'ß' => "ss",
            'œ' => "oe",
            'æ' => "ae",
            _ => " ",
        };
        out.push_str(plain);
    }
    out
}

/// The words of a name: folded, split at separators and between letters and digits.
pub fn words(s: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut digit = false;
    let mut open = false;
    for c in fold(s).chars() {
        if c == ' ' {
            open = false;
            continue;
        }
        if !open || c.is_ascii_digit() != digit {
            out.push(String::new());
        }
        digit = c.is_ascii_digit();
        open = true;
        if let Some(w) = out.last_mut() {
            w.push(c);
        }
    }
    out
}

/// Whether `key` occurs in the words: a key with a space as consecutive words, a key of up to
/// three letters as a whole word (or its plural), a key of four letters also at the end of a
/// compound word, a longer one anywhere inside a word.
fn has(words: &[String], joined: &str, key: &str) -> bool {
    if key.contains(' ') {
        let alone = |i: usize| joined.get(..i).is_some_and(|b| b.ends_with(' ')) && joined.get(i + key.len()..).is_some_and(|a| a.starts_with(' '));
        return joined.match_indices(key).any(|(i, _)| alone(i));
    }
    words.iter().any(|w| match key.len() {
        0 => false,
        1..=3 => w == key || w.strip_suffix('s') == Some(key),
        4 => w == key || w.strip_suffix('s') == Some(key) || w.ends_with(key),
        _ => w.contains(key),
    })
}

/// The entry with the longest key found in `s`.
fn longest<T: Copy>(s: &str, table: &[(&str, T)]) -> Option<(T, usize)> {
    let w: Vec<String> = words(s).into_iter().take(40).collect();
    let joined = format!(" {} ", w.join(" "));
    let mut best: Option<(T, usize)> = None;
    for (key, value) in table {
        if best.is_none_or(|(_, n)| key.len() > n) && has(&w, &joined, key) {
            best = Some((*value, key.len()));
        }
    }
    best
}

/// What a layer holds, from its name.
pub fn layer_role(name: &str) -> LayerRole {
    if beside_the_drawings(name) || name.eq_ignore_ascii_case("PDF Drawn letters") {
        return LayerRole::Annotation;
    }
    // An xref's layer is "file|layer": only the layer's own name counts.
    let own = name.rsplit('|').next().unwrap_or(name);
    let w: Vec<String> = words(own).into_iter().take(40).collect();
    let joined = format!(" {} ", w.join(" "));
    let mut best: Option<(LayerRole, u8, usize)> = None;
    for (key, role, rank) in LAYERS {
        if has(&w, &joined, key) && best.is_none_or(|(_, r, n)| (*rank, key.len()) > (r, n)) {
            best = Some((*role, *rank, key.len()));
        }
    }
    best.map_or(LayerRole::Unknown, |b| b.0)
}

use LayerRole as L;

/// (word, role, rank). A higher rank wins over a lower one: "A-WALL-DIMS" holds dimensions.
#[rustfmt::skip]
static LAYERS: &[(&str, LayerRole, u8)] = &[
    // General words, overruled by anything more precise
    ("flor", L::Pattern, 1), ("floor", L::Pattern, 1), ("piso", L::Pattern, 1), ("suelo", L::Pattern, 1), ("pavimento", L::Pattern, 1),
    ("boden", L::Pattern, 1), ("sol", L::Pattern, 1), ("dallage", L::Pattern, 1), ("beam", L::Ignore, 1), ("viga", L::Ignore, 1), ("fndn", L::Ignore, 1),
    ("foundation", L::Ignore, 1), ("cimiento", L::Ignore, 1), ("cimentacion", L::Ignore, 1), ("sect", L::Ignore, 1), ("elev", L::Ignore, 1),
    ("site", L::Site, 1), ("land", L::Site, 1), ("terreno", L::Site, 1), ("exterior", L::Site, 1), ("aussen", L::Site, 1), ("lote", L::Site, 1), ("outdoor", L::Site, 4),
    ("arch", L::Unknown, 0),
    // Building
    ("wall", L::Wall, 3), ("muro", L::Wall, 3), ("pared", L::Wall, 3), ("tabique", L::Wall, 3), ("tabiqueria", L::Wall, 3), ("mur", L::Wall, 3), ("murs", L::Wall, 3),
    ("cloison", L::Wall, 3), ("wand", L::Wall, 3), ("wande", L::Wall, 3), ("waende", L::Wall, 3), ("mauer", L::Wall, 3), ("mauerwerk", L::Wall, 3), ("parede", L::Wall, 3),
    ("alvenaria", L::Wall, 3), ("muratura", L::Wall, 3), ("parete", L::Wall, 3), ("partition", L::Wall, 3), ("albanileria", L::Wall, 3), ("mamposteria", L::Wall, 3),
    ("door", L::Door, 4), ("puerta", L::Door, 4), ("porte", L::Door, 4), ("tur", L::Door, 4), ("tuer", L::Door, 4), ("turen", L::Door, 4), ("tueren", L::Door, 4), ("porta", L::Door, 4),
    ("window", L::Window, 4), ("wind", L::Window, 4), ("glaz", L::Window, 4), ("glass", L::Window, 4), ("ventana", L::Window, 4), ("vidrio", L::Window, 4), ("cristal", L::Window, 4),
    ("fenetre", L::Window, 4), ("vitrage", L::Window, 4), ("fenster", L::Window, 4), ("janela", L::Window, 4), ("vidro", L::Window, 4), ("finestra", L::Window, 4), ("serramenti", L::Window, 4),
    ("carpinteria", L::Window, 3), ("caixilho", L::Window, 3), ("menuiserie", L::Window, 3), ("opening", L::Door, 3), ("vano", L::Door, 3),
    ("stair", L::Stair, 4), ("strs", L::Stair, 4), ("escalera", L::Stair, 4), ("escada", L::Stair, 4), ("escalier", L::Stair, 4), ("treppe", L::Stair, 4), ("scala", L::Stair, 4), ("scale", L::Stair, 3), ("ramp", L::Stair, 3),
    ("cols", L::Column, 4), ("column", L::Column, 4), ("columna", L::Column, 4), ("pilar", L::Column, 4), ("poteau", L::Column, 4), ("stutze", L::Column, 4), ("stuetze", L::Column, 4), ("pilastro", L::Column, 4),
    ("rail", L::Railing, 4), ("railing", L::Railing, 4), ("handrail", L::Railing, 4), ("baranda", L::Railing, 4), ("barandilla", L::Railing, 4), ("garde corps", L::Railing, 4), ("gelander", L::Railing, 4), ("gelaender", L::Railing, 4), ("guarda corpo", L::Railing, 4), ("ringhiera", L::Railing, 4),
    // Furniture and fixtures
    ("furn", L::Furniture, 4), ("furniture", L::Furniture, 4), ("mueble", L::Furniture, 4), ("mobiliario", L::Furniture, 4), ("mobilier", L::Furniture, 4), ("meuble", L::Furniture, 4), ("mobel", L::Furniture, 4), ("moebel", L::Furniture, 4), ("moveis", L::Furniture, 4), ("arredo", L::Furniture, 4), ("arredi", L::Furniture, 4), ("casework", L::Furniture, 4), ("case", L::Furniture, 4), ("cabinet", L::Furniture, 4), ("millwork", L::Furniture, 4), ("kitchen", L::Furniture, 4), ("cocina", L::Furniture, 4), ("cuisine", L::Furniture, 4), ("kuche", L::Furniture, 4), ("kueche", L::Furniture, 4), ("cozinha", L::Furniture, 4), ("cucina", L::Furniture, 4), ("closet", L::Furniture, 4), ("equipo", L::Furniture, 4), ("eqpm", L::Furniture, 4), ("equipment", L::Furniture, 4), ("equip", L::Furniture, 4), ("appliance", L::Furniture, 4), ("electrodomestico", L::Furniture, 4), ("countertop", L::Furniture, 4), ("worktop", L::Furniture, 4), ("meson", L::Furniture, 4), ("encimera", L::Furniture, 4),
    ("pfix", L::Fixture, 4), ("fixt", L::Fixture, 4), ("fixture", L::Fixture, 4), ("sanitar", L::Fixture, 4), ("sanitario", L::Fixture, 4), ("sanitaire", L::Fixture, 4), ("aparatos", L::Fixture, 4), ("loucas", L::Fixture, 4), ("sanitari", L::Fixture, 4), ("plumbing fixture", L::Fixture, 5),
    ("soft", L::Soft, 5), ("rug", L::Soft, 5), ("carpet", L::Soft, 5), ("alfombra", L::Soft, 5), ("tapis", L::Soft, 5), ("teppich", L::Soft, 5), ("tapete", L::Soft, 5), ("tappeto", L::Soft, 5),
    // Outdoors
    ("plnt", L::Plant, 5), ("plant", L::Plant, 3), ("planting", L::Plant, 5), ("tree", L::Plant, 5), ("arbol", L::Plant, 5), ("arboles", L::Plant, 5), ("arbre", L::Plant, 5), ("baum", L::Plant, 5), ("arvore", L::Plant, 5), ("vegetacion", L::Plant, 5), ("vegetation", L::Plant, 5), ("jardin", L::Plant, 4), ("garden", L::Plant, 4), ("garten", L::Plant, 4), ("jardim", L::Plant, 4), ("landscape", L::Plant, 4),
    ("pool", L::Pool, 5), ("piscina", L::Pool, 5), ("piscine", L::Pool, 5), ("alberca", L::Pool, 5), ("schwimmbad", L::Pool, 5),
    ("fence", L::Fence, 5), ("cerca", L::Fence, 5), ("valla", L::Fence, 5), ("cloture", L::Fence, 5), ("zaun", L::Fence, 5),
    // Services
    ("cold", L::Cold, 5), ("dcw", L::Cold, 5), ("agua fria", L::Cold, 5), ("fria", L::Cold, 5), ("eau froide", L::Cold, 5), ("kaltwasser", L::Cold, 5), ("domw", L::Cold, 4), ("water", L::Cold, 3), ("agua", L::Cold, 3),
    ("hot", L::Hot, 5), ("hotw", L::Hot, 5), ("dhw", L::Hot, 5), ("agua caliente", L::Hot, 5), ("caliente", L::Hot, 5), ("agua quente", L::Hot, 5), ("quente", L::Hot, 5), ("eau chaude", L::Hot, 5), ("warmwasser", L::Hot, 5),
    ("sanr", L::Drain, 5), ("drain", L::Drain, 5), ("drainage", L::Drain, 5), ("sewer", L::Drain, 5), ("waste", L::Drain, 5), ("desague", L::Drain, 5), ("aguas negras", L::Drain, 5), ("residual", L::Drain, 5), ("esgoto", L::Drain, 5), ("eaux usees", L::Drain, 5), ("abwasser", L::Drain, 5), ("scarico", L::Drain, 5), ("strm", L::Drain, 5), ("storm", L::Drain, 5), ("pluvial", L::Drain, 5),
    ("vent", L::Vent, 5), ("ventilacion", L::Vent, 5),
    ("gas", L::Gas, 5), ("gass", L::Gas, 5), ("ngas", L::Gas, 5), ("gaz", L::Gas, 5),
    ("supp", L::Supply, 5), ("supply", L::Supply, 5), ("suministro", L::Supply, 5), ("impulsion", L::Supply, 5), ("soufflage", L::Supply, 5), ("zuluft", L::Supply, 5), ("insuflamento", L::Supply, 5), ("duct", L::Supply, 4), ("ducto", L::Supply, 4), ("hvac", L::Supply, 3),
    ("retn", L::Return, 5), ("return", L::Return, 5), ("retorno", L::Return, 5), ("reprise", L::Return, 5), ("abluft", L::Return, 5),
    ("exhs", L::Exhaust, 5), ("exhaust", L::Exhaust, 5), ("extraccion", L::Exhaust, 5), ("exaustao", L::Exhaust, 5), ("extraction", L::Exhaust, 5), ("fortluft", L::Exhaust, 5),
    ("powr", L::Power, 5), ("power", L::Power, 5), ("electrical", L::Power, 4), ("electrico", L::Power, 4), ("electricidad", L::Power, 4), ("elektro", L::Power, 4), ("eletrica", L::Power, 4), ("tomacorriente", L::Power, 5), ("outlet", L::Power, 5), ("cond", L::Power, 5), ("conduit", L::Power, 5),
    ("data", L::Data, 5), ("tele", L::Data, 5), ("comm", L::Data, 5), ("datos", L::Data, 5), ("network", L::Data, 5),
    ("lite", L::Light, 5), ("light", L::Light, 5), ("lighting", L::Light, 5), ("lamp", L::Light, 5), ("luminaria", L::Light, 5), ("iluminacion", L::Light, 5), ("eclairage", L::Light, 5), ("beleuchtung", L::Light, 5), ("leuchte", L::Light, 5), ("iluminacao", L::Light, 5), ("illuminazione", L::Light, 5),
    // Not part of the plan itself
    ("roof", L::Ignore, 4), ("techo", L::Ignore, 4), ("cubierta", L::Ignore, 4), ("toit", L::Ignore, 4), ("dach", L::Ignore, 4), ("telhado", L::Ignore, 4), ("tetto", L::Ignore, 4),
    ("clng", L::Ignore, 4), ("ceiling", L::Ignore, 4), ("cielo", L::Ignore, 4), ("plafond", L::Ignore, 4), ("decke", L::Ignore, 4), ("forro", L::Ignore, 4),
    ("ovhd", L::Overhead, 5), ("overhead", L::Overhead, 5), ("proyeccion", L::Overhead, 5), ("projection", L::Overhead, 5), ("projecao", L::Overhead, 5),
    ("patt", L::Pattern, 6), ("pattern", L::Pattern, 6), ("mask", L::Pattern, 6), ("hatch", L::Pattern, 6), ("sombreado", L::Pattern, 6), ("achurado", L::Pattern, 6), ("hachura", L::Pattern, 6), ("schraffur", L::Pattern, 6), ("tile", L::Pattern, 5), ("ceramica", L::Pattern, 5), ("poche", L::Pattern, 6), ("fill", L::Pattern, 6), ("relleno", L::Pattern, 6),
    ("anno", L::Annotation, 7), ("iden", L::Annotation, 7), ("dims", L::Annotation, 7), ("dim", L::Annotation, 7), ("dimension", L::Annotation, 7), ("cota", L::Annotation, 7), ("cotas", L::Annotation, 7), ("cotation", L::Annotation, 7), ("bemassung", L::Annotation, 7), ("quote", L::Annotation, 7), ("text", L::Annotation, 7), ("texto", L::Annotation, 7), ("texte", L::Annotation, 7), ("note", L::Annotation, 7), ("tag", L::Annotation, 7), ("symb", L::Annotation, 7), ("symbol", L::Annotation, 7), ("simbolo", L::Annotation, 7), ("grid", L::Annotation, 7), ("axis", L::Annotation, 7), ("ejes", L::Annotation, 7), ("eje", L::Annotation, 7), ("axe", L::Annotation, 7), ("achse", L::Annotation, 7), ("eixo", L::Annotation, 7), ("area", L::Annotation, 6), ("room", L::Annotation, 6), ("legend", L::Annotation, 7), ("leyenda", L::Annotation, 7), ("title", L::Annotation, 7), ("ttlb", L::Annotation, 7), ("border", L::Annotation, 7), ("marco", L::Annotation, 6), ("rotulo", L::Annotation, 7), ("viewport", L::Annotation, 7), ("nplt", L::Annotation, 7), ("defpoints", L::Annotation, 9), ("cut", L::Annotation, 6), ("cntr", L::Annotation, 6), ("prop", L::Annotation, 5),
];

/// Library component or role of a block, by name. Roles start with `@`.
///
/// It is asked over and over about the few names a drawing has, so the answers are kept.
pub fn block_kind(name: &str) -> Option<&'static str> {
    static KNOWN: Mutex<BTreeMap<String, Option<&'static str>>> = Mutex::new(BTreeMap::new());
    const MOST: usize = 2000;
    const LONGEST: usize = 200;
    let known = || KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(k) = known().get(name) {
        return *k;
    }
    let kind = find_block_kind(name);
    let mut l = known();
    if l.len() >= MOST {
        l.clear();
    }
    if name.len() <= LONGEST {
        l.insert(name.to_string(), kind);
    }
    kind
}

fn find_block_kind(name: &str) -> Option<&'static str> {
    // "BATHROOM SINK" is a sink: the room's name says nothing about the object.
    const ROOMS: &[&str] = &[
        "bathroom",
        "bedroom",
        "livingroom",
        "diningroom",
        "room",
        "guest",
        "master",
        "standard",
        "std",
        "new",
        "plan",
        "view",
        "top",
        "block",
        "dyn",
        "dynamic",
        "2d",
        "3d",
        "outdoor",
    ];
    let kept: Vec<String> = words(name).into_iter().filter(|w| !ROOMS.contains(&w.as_str())).collect();
    longest(&kept.join(" "), BLOCKS).map(|b| b.0)
}

#[rustfmt::skip]
static BLOCKS: &[(&str, &str)] = &[
    // Openings
    ("door", "@door"), ("puerta", "@door"), ("porte", "@door"), ("tuer", "@door"), ("tur", "@door"), ("porta", "@door"), ("dr", "@door"), ("hinged", "@door"),
    ("double door", "@door2"), ("puerta doble", "@door2"), ("porte double", "@door2"), ("doppeltur", "@door2"), ("porta dupla", "@door2"), ("french door", "@door2"),
    ("sliding door", "@slide"), ("pocket door", "@slide"), ("puerta corrediza", "@slide"), ("puerta corredera", "@slide"), ("corrediza", "@slide"), ("corredera", "@slide"), ("porte coulissante", "@slide"), ("coulissante", "@slide"), ("schiebetur", "@slide"), ("schiebetuer", "@slide"), ("porta de correr", "@slide"), ("barn door", "@slide"), ("bifold", "@slide"), ("sliding", "@slide"), ("slider", "@slide"),
    ("garage", "@garage"), ("garaje", "@garage"), ("overhead door", "@garage"), ("sectional door", "@garage"), ("cochera", "@garage"), ("garagem", "@garage"), ("garagentor", "@garage"),
    ("window", "@window"), ("wndw", "@window"), ("wdw", "@window"), ("ventana", "@window"), ("fenetre", "@window"), ("fenster", "@window"), ("janela", "@window"), ("finestra", "@window"), ("casement", "@window"), ("awning", "@window"), ("glazing", "@window"), ("ventanal", "@window"), ("sliding window", "@window"), ("ventana corrediza", "@window"), ("ventana corredera", "@window"), ("window sliding", "@window"),
    // Things that are not objects of the building
    ("title", "@ignore"), ("titleblock", "@ignore"), ("border", "@ignore"), ("frame", "@ignore"), ("rotulo", "@ignore"), ("cajetin", "@ignore"), ("marco", "@ignore"), ("cartouche", "@ignore"), ("tag", "@ignore"), ("bubble", "@ignore"), ("callout", "@ignore"), ("grid", "@ignore"), ("section mark", "@ignore"), ("elevation mark", "@ignore"), ("level", "@ignore"), ("nivel", "@ignore"), ("scale", "@ignore"), ("escala", "@ignore"), ("legend", "@ignore"), ("logo", "@ignore"), ("arrow", "@ignore"), ("flecha", "@ignore"), ("revision", "@ignore"), ("detail", "@ignore"), ("keynote", "@ignore"), ("wheelchair", "@ignore"), ("turning circle", "@ignore"),
    ("north", "@north"), ("norte", "@north"), ("nord", "@north"), ("compass", "@north"), ("rosa de los vientos", "@north"), ("nordpfeil", "@north"),
    ("stair", "@stair"), ("escalera", "@stair"), ("escalier", "@stair"), ("treppe", "@stair"), ("escada", "@stair"), ("scala", "@stair"),
    ("column", "@column"), ("columna", "@column"), ("pilar", "@column"), ("poteau", "@column"), ("stutze", "@column"), ("stuetze", "@column"), ("pilastro", "@column"),
    // Bedroom
    ("bed", "bed.double"), ("cama", "bed.double"), ("lit", "bed.double"), ("bett", "bed.double"), ("letto", "bed.double"), ("queen", "bed.double"), ("king", "bed.double"), ("matrimonial", "bed.double"), ("doppelbett", "bed.double"), ("double bed", "bed.double"), ("cama doble", "bed.double"), ("lit double", "bed.double"), ("cama casal", "bed.double"),
    ("single bed", "bed.single"), ("bed single", "bed.single"), ("twin", "bed.single"), ("cama sencilla", "bed.single"), ("cama individual", "bed.single"), ("lit simple", "bed.single"), ("einzelbett", "bed.single"), ("cama solteiro", "bed.single"), ("bunk", "bed.single"), ("litera", "bed.single"), ("day bed", "bed.single"), ("daybed", "bed.single"),
    ("nightstand", "nightstand"), ("night stand", "nightstand"), ("night table", "nightstand"), ("bedside", "nightstand"), ("bed side", "nightstand"), ("nochero", "nightstand"), ("mesa de noche", "nightstand"), ("mesita de noche", "nightstand"), ("mesilla", "nightstand"), ("buro", "nightstand"), ("chevet", "nightstand"), ("table de nuit", "nightstand"), ("nachttisch", "nightstand"), ("criado mudo", "nightstand"), ("comodino", "nightstand"),
    ("wardrobe", "wardrobe"), ("closet", "wardrobe"), ("armario", "wardrobe"), ("ropero", "wardrobe"), ("placard", "wardrobe"), ("armoire", "wardrobe"), ("schrank", "wardrobe"), ("kleiderschrank", "wardrobe"), ("guarda roupa", "wardrobe"), ("roupeiro", "wardrobe"), ("armadio", "wardrobe"), ("guardarropa", "wardrobe"),
    ("dresser", "dresser"), ("chest of drawers", "dresser"), ("comoda", "dresser"), ("commode", "dresser"), ("kommode", "dresser"), ("tocador", "dresser"), ("coiffeuse", "dresser"),
    ("crib", "crib"), ("cuna", "crib"), ("berceau", "crib"), ("babybett", "crib"), ("berco", "crib"), ("cot", "crib"),
    // Living
    ("sofa", "sofa"), ("couch", "sofa"), ("canape", "sofa"), ("loveseat", "sofa"), ("love seat", "sofa"), ("settee", "sofa"), ("divano", "sofa"), ("sillon doble", "sofa"), ("sectional", "sofa.corner"), ("corner sofa", "sofa.corner"), ("sofa corner", "sofa.corner"), ("sofa l", "sofa.corner"), ("sofa en l", "sofa.corner"), ("ecksofa", "sofa.corner"), ("canape d angle", "sofa.corner"), ("chaise longue", "sofa.corner"), ("modular", "sofa.corner"),
    ("armchair", "armchair"), ("arm chair", "armchair"), ("sillon", "armchair"), ("butaca", "armchair"), ("poltrona", "armchair"), ("fauteuil", "armchair"), ("sessel", "armchair"), ("easy chair", "armchair"), ("recliner", "armchair"), ("club chair", "armchair"),
    ("lounge", "chair.lounge"), ("lounge chair", "chair.lounge"), ("eames", "chair.lounge"),
    ("coffee", "table.coffee"), ("coffee table", "table.coffee"), ("mesa de centro", "table.coffee"), ("mesa centro", "table.coffee"), ("table basse", "table.coffee"), ("couchtisch", "table.coffee"), ("mesa de cafe", "table.coffee"), ("tavolino", "table.coffee"),
    ("side table", "table.side"), ("sidetable", "table.side"), ("end table", "table.side"), ("mesa auxiliar", "table.side"), ("mesa lateral", "table.side"), ("beistelltisch", "table.side"), ("table d appoint", "table.side"),
    ("console", "console"), ("consola", "console"), ("konsole", "console"),
    ("tv", "tv.unit"), ("tvunit", "tv.unit"), ("tv unit", "tv.unit"), ("television", "tv.unit"), ("media", "tv.unit"), ("rack tv", "tv.unit"), ("meuble tv", "tv.unit"), ("mueble tv", "tv.unit"), ("fernseher", "tv.unit"), ("entertainment", "tv.unit"),
    ("bookcase", "bookcase"), ("book case", "bookcase"), ("bookshelf", "bookcase"), ("biblioteca", "bookcase"), ("librero", "bookcase"), ("libreria", "bookcase"), ("bibliotheque", "bookcase"), ("bucherregal", "bookcase"), ("estante", "bookcase"), ("shelves", "bookcase"),
    ("fireplace", "fireplace"), ("chimenea", "fireplace"), ("cheminee", "fireplace"), ("kamin", "fireplace"), ("lareira", "fireplace"), ("camino", "fireplace"),
    ("piano", "piano"), ("klavier", "piano"),
    // Dining
    ("chair", "chair.dining"), ("silla", "chair.dining"), ("chaise", "chair.dining"), ("stuhl", "chair.dining"), ("cadeira", "chair.dining"), ("sedia", "chair.dining"), ("dining chair", "chair.dining"),
    ("stool", "stool.bar"), ("bar stool", "stool.bar"), ("barstool", "stool.bar"), ("banco", "stool.bar"), ("banqueta", "stool.bar"), ("taburete", "stool.bar"), ("butaco", "stool.bar"), ("tabouret", "stool.bar"), ("hocker", "stool.bar"), ("sgabello", "stool.bar"),
    ("table", "table.dining"), ("mesa", "table.dining"), ("tisch", "table.dining"), ("tavolo", "table.dining"), ("dining", "table.dining"), ("comedor", "table.dining"), ("dining table", "table.dining"), ("esstisch", "table.dining"), ("round table", "table.round"), ("table round", "table.round"), ("mesa redonda", "table.round"), ("table ronde", "table.round"), ("tavolo rotondo", "table.round"),
    ("sideboard", "sideboard"), ("buffet", "sideboard"), ("bufetera", "sideboard"), ("bufete", "sideboard"), ("aparador", "sideboard"), ("credenza", "sideboard"), ("anrichte", "sideboard"),
    // Study
    ("desk", "desk"), ("escritorio", "desk"), ("bureau", "desk"), ("schreibtisch", "desk"), ("escrivaninha", "desk"), ("scrivania", "desk"), ("workstation", "desk"), ("puesto de trabajo", "desk"),
    ("office chair", "chair.office"), ("desk chair", "chair.office"), ("swivel", "chair.office"), ("task chair", "chair.office"), ("silla oficina", "chair.office"), ("silla escritorio", "chair.office"), ("burostuhl", "chair.office"), ("chaise de bureau", "chair.office"),
    ("computer", "screen"), ("monitor", "screen"), ("ordinateur", "screen"), ("computador", "screen"),
    ("filing", "filing.cabinet"), ("archivador", "filing.cabinet"), ("file cabinet", "filing.cabinet"), ("classeur", "filing.cabinet"), ("aktenschrank", "filing.cabinet"),
    ("meeting", "table.meeting"), ("conference", "table.meeting"), ("sala de juntas", "table.meeting"), ("besprechung", "table.meeting"), ("reuniao", "table.meeting"),
    ("screen", "@screen"), ("biombo", "@screen"), ("celosia", "@screen"), ("room divider", "@screen"), ("paravent", "@screen"), ("slat", "@screen"), ("divisoria", "@screen"), ("raumteiler", "@screen"),
    ("bench", "bench.outdoor"), ("banca", "bench.outdoor"), ("sitzbank", "bench.outdoor"), ("panca", "bench.outdoor"), ("banc", "bench.outdoor"),
    // Kitchen
    ("kitchen", "@kitchen"), ("cocina", "@kitchen"), ("cuisine", "@kitchen"), ("kuche", "@kitchen"), ("kueche", "@kitchen"), ("cozinha", "@kitchen"), ("cucina", "@kitchen"), ("cocineta", "@kitchen"), ("counter", "@kitchen"), ("worktop", "@kitchen"), ("countertop", "@kitchen"), ("meson", "@kitchen"), ("encimera", "@kitchen"), ("base cabinet", "@kitchen"), ("base unit", "@kitchen"), ("unit base", "@kitchen"), ("kitchen unit", "@kitchen"), ("mueble bajo", "@kitchen"), ("unterschrank", "@kitchen"), ("meuble bas", "@kitchen"), ("armario inferior", "@kitchen"), ("base cucina", "@kitchen"), ("cabinet base", "@kitchen"), ("gabinete", "@kitchen"),
    ("wall cabinet", "cabinet.wall"), ("wall unit", "cabinet.wall"), ("mueble alto", "cabinet.wall"), ("meuble haut", "cabinet.wall"), ("oberschrank", "cabinet.wall"), ("tall unit", "cabinet.tall"), ("hochschrank", "cabinet.tall"), ("upper cabinet", "cabinet.wall"), ("alacena", "cabinet.wall"), ("tall cabinet", "cabinet.tall"), ("pantry", "cabinet.tall"), ("despensero", "cabinet.tall"), ("cabinet", "cabinet.base"),
    ("island", "kitchen.island"), ("isla", "kitchen.island"), ("ilot", "kitchen.island"), ("kucheninsel", "kitchen.island"), ("ilha", "kitchen.island"), ("isola", "kitchen.island"),
    ("sink", "@sink"), ("kitchen sink", "kitchen.sink"), ("lavaplatos", "kitchen.sink"), ("fregadero", "kitchen.sink"), ("tarja", "kitchen.sink"), ("evier", "kitchen.sink"), ("spule", "kitchen.sink"), ("spuele", "kitchen.sink"), ("pia cozinha", "kitchen.sink"), ("cuba", "kitchen.sink"), ("lavello", "kitchen.sink"),
    ("cooktop", "cooktop.gas"), ("hob", "cooktop.gas"), ("burner", "cooktop.gas"), ("estufa", "range"), ("fogon", "cooktop.gas"), ("placa de coccion", "cooktop.electric"), ("vitroceramica", "cooktop.electric"), ("induction", "cooktop.electric"), ("plaque de cuisson", "cooktop.electric"), ("kochfeld", "cooktop.electric"), ("cooktop electric", "cooktop.electric"), ("electric cooktop", "cooktop.electric"),
    ("range", "range"), ("stove", "range"), ("cooker", "range"), ("cuisiniere", "range"), ("herd", "range"), ("fogao", "range"), ("fornello", "range"),
    ("hood", "hood"), ("campana", "hood"), ("hotte", "hood"), ("dunstabzug", "hood"), ("coifa", "hood"), ("cappa", "hood"),
    ("oven", "oven"), ("horno", "oven"), ("four", "oven"), ("backofen", "oven"), ("forno", "oven"),
    ("refrigerator", "refrigerator"), ("fridge", "refrigerator"), ("freezer", "refrigerator"), ("refrigerador", "refrigerator"), ("nevera", "refrigerator"), ("frigorifico", "refrigerator"), ("heladera", "refrigerator"), ("frigo", "refrigerator"), ("refrigerateur", "refrigerator"), ("kuhlschrank", "refrigerator"), ("kuehlschrank", "refrigerator"), ("geladeira", "refrigerator"), ("ref", "refrigerator"),
    ("dishwasher", "dishwasher"), ("lavavajillas", "dishwasher"), ("lave vaisselle", "dishwasher"), ("spulmaschine", "dishwasher"), ("geschirrspuler", "dishwasher"), ("lava louca", "dishwasher"), ("lavastoviglie", "dishwasher"),
    ("microwave", "microwave"), ("microondas", "microwave"), ("micro ondes", "microwave"), ("mikrowelle", "microwave"),
    // Bathroom
    ("toilet", "toilet"), ("wc", "toilet"), ("water closet", "toilet"), ("inodoro", "toilet"), ("sanitario", "toilet"), ("excusado", "toilet"), ("retrete", "toilet"), ("poceta", "toilet"), ("toilette", "toilet"), ("cuvette", "toilet"), ("toilettes", "toilet"), ("klosett", "toilet"), ("vaso sanitario", "toilet"), ("bacia sanitaria", "toilet"), ("water", "toilet"),
    ("bidet", "bidet"), ("bide", "bidet"), ("urinal", "urinal"), ("orinal", "urinal"), ("urinoir", "urinal"), ("mictorio", "urinal"), ("orinario", "urinal"),
    ("vanity", "vanity"), ("double vanity", "vanity"), ("mueble de bano", "vanity"), ("waschtisch", "vanity"), ("meuble vasque", "vanity"), ("tocador bano", "vanity"),
    ("basin", "basin"), ("washbasin", "basin"), ("wash basin", "basin"), ("lavatory", "basin"), ("lavabo", "basin"), ("lavamanos", "basin"), ("waschbecken", "basin"), ("lavatorio", "basin"), ("vasque", "basin"), ("lav", "basin"), ("pedestal", "basin"), ("lavandino", "basin"),
    ("shower", "shower"), ("ducha", "shower"), ("regadera", "shower"), ("douche", "shower"), ("dusche", "shower"), ("chuveiro", "shower"), ("doccia", "shower"),
    ("bathtub", "bathtub"), ("bath tub", "bathtub"), ("tub", "bathtub"), ("bath", "bathtub"), ("tina", "bathtub"), ("banera", "bathtub"), ("baignoire", "bathtub"), ("badewanne", "bathtub"), ("wanne", "bathtub"), ("banheira", "bathtub"), ("vasca", "bathtub"), ("jacuzzi", "bathtub"), ("built in bathtub", "bathtub.builtin"), ("alcove tub", "bathtub.builtin"),
    ("towel", "towel.rail"), ("toallero", "towel.rail"), ("seche serviettes", "towel.rail"), ("handtuch", "towel.rail"), ("mirror", "mirror"), ("espejo", "mirror"), ("miroir", "mirror"), ("spiegel", "mirror"), ("espelho", "mirror"),
    // Laundry, plant room, services
    ("washer", "washer"), ("washing machine", "washer"), ("lavadora", "washer"), ("lave linge", "washer"), ("waschmaschine", "washer"), ("maquina de lavar", "washer"), ("lavarropas", "washer"), ("lavatrice", "washer"), ("wm", "washer"),
    ("dryer", "dryer"), ("secadora", "dryer"), ("seche linge", "dryer"), ("trockner", "dryer"), ("waschetrockner", "dryer"), ("asciugatrice", "dryer"),
    ("laundry", "sink.laundry"), ("laundry sink", "sink.laundry"), ("lavadero", "sink.laundry"), ("pileta", "sink.laundry"), ("tanque lavar", "sink.laundry"), ("utility sink", "sink.laundry"),
    ("heater", "@heater"), ("water heater", "@heater"), ("boiler", "@heater"), ("calentador", "@heater"), ("chauffe eau", "@heater"), ("warmwasserbereiter", "@heater"), ("aquecedor", "@heater"), ("termotanque", "water.heater.tank"), ("wh", "@heater"),
    ("furnace", "furnace"), ("ahu", "furnace"), ("air handler", "furnace"), ("fan coil", "furnace"), ("manejadora", "furnace"), ("fcu", "furnace"),
    ("condenser", "condenser"), ("condensing unit", "condenser"), ("condensador", "condenser"), ("condensadora", "condenser"), ("heat pump", "condenser"), ("air conditioner", "condenser"), ("mini split", "condenser"),
    ("panel", "panel.electrical"), ("panelboard", "panel.electrical"), ("electrical panel", "panel.electrical"), ("breaker", "panel.electrical"), ("tablero", "panel.electrical"), ("tableau electrique", "panel.electrical"), ("verteiler", "panel.electrical"), ("quadro", "panel.electrical"), ("cuadro electrico", "panel.electrical"),
    ("gas meter", "meter.gas"), ("medidor gas", "meter.gas"), ("meter gas", "meter.gas"), ("electric meter", "meter.electric"), ("medidor", "meter.electric"), ("contador", "meter.electric"), ("compteur", "meter.electric"),
    ("diffuser", "diffuser.supply"), ("difusor", "diffuser.supply"), ("diffuseur", "diffuser.supply"), ("grille", "grille.return"), ("rejilla", "grille.return"), ("exhaust fan", "fan.exhaust"), ("extractor", "fan.exhaust"), ("fan exhaust", "fan.exhaust"),
    ("receptacle", "receptacle"), ("outlet", "receptacle"), ("socket", "receptacle"), ("tomacorriente", "receptacle"), ("enchufe", "receptacle"), ("prise", "receptacle"), ("steckdose", "receptacle"), ("tomada", "receptacle"), ("duplex", "receptacle"),
    ("switch", "switch"), ("interruptor", "switch"), ("apagador", "switch"), ("interrupteur", "switch"), ("lichtschalter", "switch"), ("smoke", "smoke.alarm"), ("detector", "smoke.alarm"), ("smoke detector", "smoke.alarm"),
    ("shelf", "@shelf"), ("shelving", "@shelf"), ("rack", "@shelf"), ("estanteria", "@shelf"), ("etagere", "@shelf"), ("regal", "@shelf"), ("prateleira", "@shelf"), ("repisa", "@shelf"), ("scaffale", "@shelf"),
    // Lamps
    ("downlight", "lamp.downlight"), ("recessed", "lamp.downlight"), ("spot", "lamp.downlight"), ("spotlight", "lamp.downlight"), ("ojo de buey", "lamp.downlight"), ("einbaustrahler", "lamp.downlight"), ("pendant", "lamp.pendant"), ("colgante", "lamp.pendant"), ("suspension", "lamp.pendant"), ("pendelleuchte", "lamp.pendant"), ("pendente", "lamp.pendant"),
    ("chandelier", "lamp.chandelier"), ("candelabro", "lamp.chandelier"), ("arana", "lamp.chandelier"), ("lustre", "lamp.chandelier"), ("kronleuchter", "lamp.chandelier"),
    ("floor lamp", "lamp.floor"), ("floorlamp", "lamp.floor"), ("lampara de pie", "lamp.floor"), ("lampadaire", "lamp.floor"), ("stehlampe", "lamp.floor"), ("table lamp", "lamp.table"), ("lampara de mesa", "lamp.table"), ("tischlampe", "lamp.table"),
    ("wall lamp", "lamp.wall"), ("wall light", "lamp.wall"), ("sconce", "lamp.wall"), ("aplique", "lamp.wall"), ("applique", "lamp.wall"), ("wandleuchte", "lamp.wall"), ("arandela", "lamp.wall"),
    ("linear light", "lamp.linear"), ("fluorescent", "lamp.linear"), ("fluorescente", "lamp.linear"), ("troffer", "lamp.linear"), ("lamp", "lamp.ceiling"), ("lampara", "lamp.ceiling"), ("ceiling light", "lamp.ceiling"), ("ceiling lamp", "lamp.ceiling"), ("light fixture", "lamp.ceiling"), ("luminaria", "lamp.ceiling"), ("plafon", "lamp.ceiling"), ("plafonnier", "lamp.ceiling"), ("deckenleuchte", "lamp.ceiling"), ("street lamp", "lamp.street"),
    // Decoration
    ("rug", "rug"), ("carpet", "rug"), ("alfombra", "rug"), ("tapis", "rug"), ("teppich", "rug"), ("tapete", "rug"), ("tappeto", "rug"), ("curtain", "curtain"), ("cortina", "curtain"), ("rideau", "curtain"), ("vorhang", "curtain"), ("painting", "painting"), ("cuadro", "painting"), ("vase", "vase"), ("florero", "vase"),
    ("plant", "plant.indoor"), ("planta", "plant.indoor"), ("planter", "plant.indoor"), ("matera", "plant.indoor"), ("maceta", "plant.indoor"), ("plante", "plant.indoor"), ("pflanze", "plant.indoor"), ("vaso planta", "plant.indoor"), ("potted", "plant.indoor"),
    // Outdoors
    ("lounger", "lounger"), ("sun lounger", "lounger"), ("sunbed", "lounger"), ("tumbona", "lounger"), ("asoleadora", "lounger"), ("deck chair", "lounger"), ("bain de soleil", "lounger"), ("sonnenliege", "lounger"), ("liege", "lounger"), ("espreguicadeira", "lounger"),
    ("outdoor sofa", "sofa.outdoor"), ("garden sofa", "sofa.outdoor"), ("grill", "grill"), ("bbq", "grill"), ("barbecue", "grill"), ("asador", "grill"), ("parrilla", "grill"), ("churrasqueira", "grill"), ("umbrella", "umbrella"), ("parasol", "umbrella"), ("sombrilla", "umbrella"), ("sonnenschirm", "umbrella"), ("guarda sol", "umbrella"),
    ("pergola", "pergola"), ("carport", "carport"), ("pool", "pool"), ("piscina", "pool"), ("piscine", "pool"), ("alberca", "pool"), ("schwimmbecken", "pool"), ("fence", "fence"), ("bin", "bin"), ("trash", "bin"), ("caneca", "bin"), ("basura", "bin"), ("poubelle", "bin"), ("lixeira", "bin"),
    ("tree", "tree"), ("arbol", "tree"), ("arbre", "tree"), ("baum", "tree"), ("arvore", "tree"), ("albero", "tree"), ("conifer", "tree.conifer"), ("pine", "tree.conifer"), ("pino", "tree.conifer"), ("cipres", "tree.conifer"), ("palm", "tree.palm"), ("palma", "tree.palm"), ("palmera", "tree.palm"), ("palmier", "tree.palm"), ("palmeira", "tree.palm"),
    ("shrub", "shrub"), ("bush", "shrub"), ("arbusto", "shrub"), ("buisson", "shrub"), ("strauch", "shrub"), ("hedge", "hedge"), ("seto", "hedge"), ("haie", "hedge"), ("hecke", "hedge"), ("grass", "grass.tuft"),
    ("car", "car"), ("auto", "car"), ("carro", "car"), ("coche", "car"), ("vehicle", "car"), ("vehiculo", "car"), ("voiture", "car"), ("sedan", "car"), ("suv", "car"), ("pkw", "car"), ("truck", "car"), ("camioneta", "car"), ("macchina", "car"), ("bicycle", "bicycle"), ("bike", "bicycle"), ("bicicleta", "bicycle"), ("velo", "bicycle"), ("fahrrad", "bicycle"), ("person", "person"), ("people", "person"), ("persona", "person"), ("human", "person"),
];

/// The room a text names.
pub fn room_kind(text: &str) -> Option<RoomKind> {
    let k = longest(text, ROOMS).map(|b| b.0)?;
    // An open living room with its kitchen is finished as a living room.
    Some(if matches!(k, RoomKind::Kitchen | RoomKind::Dining) && room_kinds(text).contains(&RoomKind::Living) { RoomKind::Living } else { k })
}

/// Every room a text names, in the order of the kinds: "LIVING, DINING AND KITCHEN" names three.
pub fn room_kinds(text: &str) -> Vec<RoomKind> {
    let w: Vec<String> = words(text).into_iter().take(40).collect();
    let joined = format!(" {} ", w.join(" "));
    let mut out: Vec<RoomKind> = ROOMS.iter().filter(|(k, _)| has(&w, &joined, k)).map(|(_, r)| *r).collect();
    out.sort();
    out.dedup();
    out
}

use RoomKind as R;

#[rustfmt::skip]
static ROOMS: &[(&str, RoomKind)] = &[
    ("bedroom", R::Bedroom), ("bed room", R::Bedroom), ("bed", R::Bedroom), ("master", R::Bedroom), ("br", R::Bedroom), ("bdrm", R::Bedroom), ("guest room", R::Bedroom), ("dormitorio", R::Bedroom), ("habitacion", R::Bedroom), ("alcoba", R::Bedroom), ("recamara", R::Bedroom), ("cuarto", R::Bedroom), ("chambre", R::Bedroom), ("schlafzimmer", R::Bedroom), ("kinderzimmer", R::Bedroom), ("zimmer", R::Bedroom), ("quarto", R::Bedroom), ("suite", R::Bedroom), ("camera", R::Bedroom), ("camera da letto", R::Bedroom), ("nursery", R::Bedroom),
    ("bathroom", R::Bathroom), ("bath", R::Bathroom), ("shower room", R::Bathroom), ("ensuite", R::Bathroom), ("en suite", R::Bathroom), ("bano", R::Bathroom), ("salle de bain", R::Bathroom), ("salle de bains", R::Bathroom), ("salle d eau", R::Bathroom), ("sdb", R::Bathroom), ("badezimmer", R::Bathroom), ("bad", R::Bathroom), ("banheiro", R::Bathroom), ("casa de banho", R::Bathroom), ("bagno", R::Bathroom), ("bwc", R::Bathroom),
    ("wc", R::Wc), ("guest wc", R::Wc), ("powder", R::Wc), ("powder room", R::Wc), ("toilet", R::Wc), ("half bath", R::Wc), ("cloakroom", R::Wc), ("medio bano", R::Wc), ("aseo", R::Wc), ("bano social", R::Wc), ("bano auxiliar", R::Wc), ("toilettes", R::Wc), ("gaste wc", R::Wc), ("lavabo", R::Wc), ("servicio sanitario", R::Wc),
    ("kitchen", R::Kitchen), ("kitchenette", R::Kitchen), ("cocina", R::Kitchen), ("cocineta", R::Kitchen), ("cuisine", R::Kitchen), ("kuche", R::Kitchen), ("kueche", R::Kitchen), ("cozinha", R::Kitchen), ("copa", R::Kitchen), ("cucina", R::Kitchen),
    ("living", R::Living), ("living room", R::Living), ("lounge", R::Living), ("family room", R::Living), ("sitting room", R::Living), ("great room", R::Living), ("den", R::Living), ("sala", R::Living), ("salon", R::Living), ("estar", R::Living), ("sala de estar", R::Living), ("sejour", R::Living), ("wohnzimmer", R::Living), ("wohnen", R::Living), ("soggiorno", R::Living), ("tv room", R::Living), ("media room", R::Living),
    ("dining", R::Dining), ("dining room", R::Dining), ("comedor", R::Dining), ("salle a manger", R::Dining), ("esszimmer", R::Dining), ("essen", R::Dining), ("jantar", R::Dining), ("sala de jantar", R::Dining), ("sala da pranzo", R::Dining), ("breakfast", R::Dining),
    ("hall", R::Hall), ("hallway", R::Hall), ("corridor", R::Hall), ("passage", R::Hall), ("landing", R::Hall), ("foyer", R::Hall), ("entry", R::Hall), ("lobby", R::Hall), ("vestibule", R::Hall), ("vestibulo", R::Hall), ("pasillo", R::Hall), ("corredor", R::Hall), ("recibidor", R::Hall), ("circulacion", R::Hall), ("hall de acceso", R::Hall), ("couloir", R::Hall), ("entree", R::Hall), ("degagement", R::Hall), ("flur", R::Hall), ("diele", R::Hall), ("gang", R::Hall), ("circulacao", R::Hall), ("corridoio", R::Hall), ("ingresso", R::Hall),
    ("study", R::Study), ("office", R::Study), ("home office", R::Study), ("library", R::Study), ("estudio", R::Study), ("oficina", R::Study), ("despacho", R::Study), ("biblioteca", R::Study), ("bureau", R::Study), ("arbeitszimmer", R::Study), ("buro", R::Study), ("escritorio", R::Study), ("studio", R::Study), ("ufficio", R::Study), ("meeting", R::Study), ("sala de juntas", R::Study), ("sala de reuniones", R::Study), ("conference", R::Study),
    ("laundry", R::Laundry), ("utility", R::Laundry), ("lavanderia", R::Laundry), ("zona de ropas", R::Laundry), ("ropas", R::Laundry), ("lavadero", R::Laundry), ("cuarto de lavado", R::Laundry), ("buanderie", R::Laundry), ("waschkuche", R::Laundry), ("hauswirtschaft", R::Laundry), ("hwr", R::Laundry), ("area de servico", R::Laundry), ("lavandaria", R::Laundry),
    ("storage", R::Storage), ("store", R::Storage), ("store room", R::Storage), ("pantry", R::Storage), ("deposito", R::Storage), ("bodega", R::Storage), ("despensa", R::Storage), ("cuarto util", R::Storage), ("trastero", R::Storage), ("cellier", R::Storage), ("debarras", R::Storage), ("rangement", R::Storage), ("abstellraum", R::Storage), ("lager", R::Storage), ("keller", R::Storage), ("ripostiglio", R::Storage), ("arrumos", R::Storage),
    ("plant room", R::Plant), ("mechanical", R::Plant), ("mech", R::Plant), ("machine room", R::Plant), ("boiler room", R::Plant), ("cuarto de maquinas", R::Plant), ("cuarto tecnico", R::Plant), ("local technique", R::Plant), ("chaufferie", R::Plant), ("technik", R::Plant), ("heizung", R::Plant), ("casa de maquinas", R::Plant), ("locale tecnico", R::Plant),
    ("closet", R::Closet), ("dressing", R::Closet), ("dressing room", R::Closet), ("walk in closet", R::Closet), ("walk in", R::Closet), ("wic", R::Closet), ("wardrobe", R::Closet), ("vestidor", R::Closet), ("vestier", R::Closet), ("ankleide", R::Closet), ("cabina armadio", R::Closet),
    ("garage", R::Garage), ("garaje", R::Garage), ("cochera", R::Garage), ("parqueadero", R::Garage), ("garagem", R::Garage), ("autorimessa", R::Garage),
    ("stair", R::Stairs), ("stairs", R::Stairs), ("escaleras", R::Stairs), ("escalera", R::Stairs), ("escalier", R::Stairs), ("treppe", R::Stairs), ("treppenhaus", R::Stairs), ("escada", R::Stairs), ("scale", R::Stairs),
    ("terrace", R::Terrace), ("deck", R::Terrace), ("patio", R::Terrace), ("porch", R::Terrace), ("balcony", R::Terrace), ("veranda", R::Terrace), ("terraza", R::Terrace), ("balcon", R::Terrace), ("porche", R::Terrace), ("terrasse", R::Terrace), ("balkon", R::Terrace), ("terraco", R::Terrace), ("varanda", R::Terrace), ("alpendre", R::Terrace), ("terrazza", R::Terrace), ("loggia", R::Terrace),
    ("pool", R::Pool), ("swimming pool", R::Pool), ("piscina", R::Pool), ("piscine", R::Pool), ("alberca", R::Pool), ("schwimmbad", R::Pool),
    ("driveway", R::Driveway), ("carport", R::Carport), ("parking", R::Driveway), ("entrada vehicular", R::Driveway), ("estacionamiento", R::Driveway), ("einfahrt", R::Driveway), ("allee", R::Driveway), ("stellplatz", R::Driveway), ("estacionamento", R::Driveway),
    ("garden", R::Garden), ("yard", R::Garden), ("lawn", R::Garden), ("jardin", R::Garden), ("garten", R::Garden), ("jardim", R::Garden), ("giardino", R::Garden), ("quintal", R::Garden), ("zona verde", R::Garden),
];

/// The storey a plan's title names: 0 the ground floor, 1 the one above, -1 a basement. The
/// second value tells whether the title counts from "first floor" (which is the ground floor in
/// some countries and the one above it in others).
pub fn storey(text: &str) -> Option<(i32, bool)> {
    let w = words(text);
    let j = format!(" {} ", w.join(" "));
    let any = |keys: &[&str]| keys.iter().any(|k| j.contains(&format!(" {k} ")));
    if any(&[
        "basement",
        "cellar",
        "sotano",
        "semisotano",
        "sous sol",
        "untergeschoss",
        "kellergeschoss",
        "subsolo",
        "cave",
        "seminterrato",
        "lower level",
    ]) {
        let deep = w.iter().filter_map(|x| x.parse::<i32>().ok()).find(|n| (1..=9).contains(n)).unwrap_or(1);
        return Some((-deep, false));
    }
    if any(&[
        "ground floor",
        "ground level",
        "planta baja",
        "piso terreo",
        "terreo",
        "rez de chaussee",
        "rdc",
        "erdgeschoss",
        "eg",
        "piano terra",
        "pavimento terreo",
        "main floor",
        "main level",
        "planta principal",
    ]) {
        return Some((0, false));
    }
    if any(&["attic", "loft", "atico", "altillo", "buhardilla", "combles", "grenier", "dachgeschoss", "dg", "sotao", "mansarda"]) {
        return Some((50, false));
    }
    if any(&["upper floor", "upper level", "planta alta", "obergeschoss", "og", "pavimento superior", "piso superior", "etage"])
        && !w.iter().any(|x| x.parse::<i32>().is_ok())
    {
        return Some((1, false));
    }
    let storey_word = |x: &str| {
        matches!(
            x,
            "floor"
                | "level"
                | "storey"
                | "story"
                | "piso"
                | "planta"
                | "nivel"
                | "etage"
                | "niveau"
                | "obergeschoss"
                | "og"
                | "andar"
                | "pavimento"
                | "piano"
                | "stock"
                | "stockwerk"
                | "geschoss"
        )
    };
    const ORDINALS: &[(&str, i32)] = &[
        ("first", 1),
        ("second", 2),
        ("third", 3),
        ("fourth", 4),
        ("fifth", 5),
        ("primer", 1),
        ("primera", 1),
        ("primero", 1),
        ("segundo", 2),
        ("segunda", 2),
        ("tercer", 3),
        ("tercera", 3),
        ("cuarto", 4),
        ("cuarta", 4),
        ("premier", 1),
        ("deuxieme", 2),
        ("troisieme", 3),
        ("erstes", 1),
        ("zweites", 2),
        ("drittes", 3),
        ("primeiro", 1),
        ("terceiro", 3),
        ("primo", 1),
        ("secondo", 2),
        ("terzo", 3),
    ];
    let above = |x: &str| matches!(x, "etage" | "obergeschoss" | "og" | "andar" | "stock" | "piano");
    for (i, x) in w.iter().enumerate() {
        if !storey_word(x) {
            continue;
        }
        let near = |k: usize| w.get(k).map(String::as_str);
        let number =
            |s: &str| ORDINALS.iter().find(|(o, _)| *o == s).map(|(_, n)| *n).or_else(|| s.parse::<i32>().ok().filter(|n| (0..=99).contains(n)));
        // "2nd floor" and "1er etage" split into "2", "nd", "floor".
        let before = i.checked_sub(1).and_then(near).and_then(number).or_else(|| {
            let suffix = i
                .checked_sub(1)
                .and_then(near)
                .is_some_and(|s| matches!(s, "st" | "nd" | "rd" | "th" | "er" | "eme" | "e" | "o" | "a" | "do" | "ro" | "da" | "ra"));
            if suffix { i.checked_sub(2).and_then(near).and_then(number) } else { None }
        });
        if let Some(n) = before.or_else(|| near(i + 1).and_then(number)) {
            return Some(if above(x) { (n, false) } else { (n, true) });
        }
    }
    None
}

/// Words for storeys, and for one.
const STOREYS: &[&str] = &[
    "floors",
    "levels",
    "storeys",
    "stories",
    "pisos",
    "plantas",
    "niveles",
    "etages",
    "niveaux",
    "andares",
    "pavimentos",
    "piani",
    "geschosse",
    "obergeschosse",
];
const STOREY: &[&str] = &[
    "floor",
    "level",
    "storey",
    "story",
    "piso",
    "planta",
    "nivel",
    "etage",
    "niveau",
    "andar",
    "pavimento",
    "piano",
    "geschoss",
    "regelgeschoss",
    "standardgeschoss",
];

/// Whether a text has a word for a storey.
pub fn names_a_storey(text: &str) -> bool {
    text.len() < 120 && words(text).iter().any(|x| STOREY.contains(&x.as_str()) || STOREYS.contains(&x.as_str()))
}

/// What a title says about a plan that stands for several storeys.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Several {
    /// It is called typical.
    pub typical: bool,
    /// The first and the last of them: "LEVELS 2-5".
    pub span: Option<(i32, i32)>,
}

/// Whether one plan stands for several storeys: "TYPICAL FLOOR", "LEVELS 2 TO 5", "PLANTA TIPO (2-4)".
pub fn several(text: &str) -> Several {
    let w = words(text);
    let is = |k: &[&str]| w.iter().any(|x| k.contains(&x.as_str()));
    let typical = is(&["typical", "typ", "tipo", "tipica", "tipico", "courant", "courante", "regelgeschoss", "standardgeschoss"]);
    let (plural, one) = (is(STOREYS), is(STOREY));
    // Whole numbers, not the parts of a level or of a scale.
    let mut numbers: Vec<(i32, usize, usize)> = Vec::new();
    let mut from: Option<usize> = None;
    for (i, c) in text.char_indices().chain([(text.len(), ' ')]) {
        match (from, c.is_ascii_digit()) {
            (None, true) => from = Some(i),
            (Some(a), false) => {
                let point = |c: char| matches!(c, '.' | ',' | ':' | '/' | '\'');
                let joined = |near: Option<char>, next: Option<char>| near.is_some_and(point) && next.is_some_and(|c| c.is_ascii_digit());
                let (mut before, mut after) = (text.get(..a).unwrap_or("").chars().rev(), text.get(i..).unwrap_or("").chars());
                let cut = joined(before.next(), before.next()) || joined(after.next(), after.next());
                if let Some(n) = text.get(a..i).and_then(|t| t.parse::<i32>().ok()).filter(|n| !cut && (0..=199).contains(n)) {
                    numbers.push((n, a, i));
                }
                from = None;
            }
            _ => {}
        }
    }
    let span = numbers.windows(2).find_map(|p| {
        let [(a, _, end), (b, start, _)] = p else { return None };
        let between = text.get(*end..*start)?;
        let word = fold(between);
        let dash = matches!(between.trim(), "-" | "\u{2013}" | "\u{2014}" | "\u{2012}");
        let to = word.split(' ').any(|x| ["to", "a", "al", "bis", "au", "hasta", "through", "thru", "ate"].contains(&x));
        let list = matches!(between.trim(), "," | "&" | "+") || matches!(word.trim(), "and" | "y" | "e" | "et" | "und");
        let meant = if dash || list { typical || plural } else { to && (typical || plural || one) };
        (b > a && meant).then_some((*a, *b))
    });
    // "LEVELS 2, 3 AND 4": the last of them.
    let span = span.map(|(a, b)| {
        let more = numbers.iter().map(|n| n.0).skip_while(|n| *n != b).skip(1);
        (a, more.fold(b, |last, n| if n == last + 1 { n } else { last }))
    });
    Several { typical, span }
}

/// Whether a room is an upright shaft: a lift, ducts, pipes.
pub fn is_shaft(text: &str) -> bool {
    let w = words(text);
    w.iter().any(|x| {
        [
            "shaft",
            "elevator",
            "lift",
            "ascensor",
            "ducto",
            "ductos",
            "patinillo",
            "patinejo",
            "gaine",
            "aufzug",
            "schacht",
            "elevador",
            "shafts",
            "riser",
            "risers",
            "ascenseur",
            "montacargas",
            "ascensore",
            "cavedio",
        ]
        .contains(&x.as_str())
    })
}

/// Whether a layer of a sheet from paper holds what is written beside its drawings: notes,
/// schedules, legends, the title block. Its texts speak of plans and are the title of none.
pub fn beside_the_drawings(layer: &str) -> bool {
    ["PDF Notes", "PDF Tables", "PDF Title block", "PDF Legends"].iter().any(|n| layer.eq_ignore_ascii_case(n))
}

/// The line of a text that can be a title: short, and not a sentence.
pub fn title_line(text: &str) -> Option<&str> {
    let l = text.lines().map(str::trim).find(|l| !l.is_empty())?;
    (l.chars().count() <= 80 && l.split_whitespace().count() <= 10 && !(l.ends_with('.') && l.split_whitespace().count() > 4)).then_some(l)
}

/// Whether a title says that it stands under a plan, of whatever storey.
pub fn plan_title(text: &str) -> bool {
    let w = words(text);
    w.iter().any(|x| matches!(x.as_str(), "plan" | "planta" | "grundriss" | "pianta" | "plattegrond")) && !other_view(text)
}

/// Whether a title says that the drawing over it is not a floor plan.
pub fn other_view(text: &str) -> bool {
    let w = words(text);
    let j = format!(" {} ", w.join(" "));
    [
        "elevation",
        "elevations",
        "section",
        "sections",
        "roof plan",
        "site plan",
        "detail",
        "details",
        "ceiling plan",
        "foundation plan",
        "fachada",
        "alzado",
        "corte",
        "seccion",
        "detalle",
        "planta de cubierta",
        "planta de techos",
        "planta de cimientos",
        "facade",
        "coupe",
        "schnitt",
        "ansicht",
        "dachaufsicht",
        "elevacao",
        "cortes",
        "planta de cobertura",
        "prospetto",
        "sezione",
        "isometric",
        "perspective",
    ]
    .iter()
    .any(|k| j.contains(&format!(" {k} ")))
}

/// Whether a text is a mark such as `D1`, `W-03` or `P2A`.
pub fn is_mark(s: &str) -> bool {
    let t = s.trim();
    if t.len() > 7 || !t.is_ascii() {
        return false;
    }
    let letters = t.chars().take_while(char::is_ascii_alphabetic).count();
    let rest = t.get(letters..).unwrap_or("").trim_start_matches(['-', '.', ' ']);
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    let tail = rest.get(digits..).unwrap_or("");
    (1..=3).contains(&letters) && (1..=3).contains(&digits) && tail.len() <= 1 && tail.chars().all(|c| c.is_ascii_alphabetic())
}

/// The plain text of multiline text contents: formatting codes removed, `\P` as a line break.
pub fn plain_mtext(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        match c {
            '{' | '}' => {}
            '\\' => match it.next() {
                Some('P' | 'X') => out.push('\n'),
                Some('~') => out.push(' '),
                Some(e @ ('\\' | '{' | '}')) => out.push(e),
                Some('L' | 'l' | 'O' | 'o' | 'K' | 'k' | 'N') | None => {}
                Some('S') => {
                    for e in it.by_ref().take_while(|e| *e != ';') {
                        out.push(if matches!(e, '^' | '#') { '/' } else { e });
                    }
                }
                Some(_) => {
                    let _ = it.by_ref().take(200).take_while(|e| *e != ';').count();
                }
            },
            '%' => out.push('%'),
            _ => out.push(c),
        }
    }
    out.replace("%%c", "").replace("%%d", "").replace("%%p", "+-").replace("%%u", "").replace("%%U", "")
}

/// A decimal number at the start of `s` (comma or point) and what follows.
fn number(s: &str) -> Option<(f64, &str)> {
    let n = s.char_indices().take_while(|(_, c)| c.is_ascii_digit() || matches!(c, '.' | ',')).map(|(i, c)| i + c.len_utf8()).last()?;
    let v: f64 = s.get(..n)?.trim_end_matches(['.', ',']).replace(',', ".").parse().ok()?;
    (v.is_finite() && v.abs() < 1e7).then_some((v, s.get(n..).unwrap_or("")))
}

/// `3'-0"`, `6'8"`, `36"` in metres and what follows.
fn feet_inches(s: &str) -> Option<(f64, &str)> {
    let (a, rest) = number(s)?;
    let rest = rest.trim_start();
    if let Some(r) = rest.strip_prefix(['\'', '’', '′']) {
        let r2 = r.trim_start_matches(['-', ' ']);
        if let Some((i, r3)) = number(r2) {
            let (part, r3) = fraction(r3).unwrap_or((0.0, r3));
            let r3 = r3.trim_start_matches(['"', '”', '″']);
            return (i < 12.0).then_some(((a * 12.0 + i + part) * 0.0254, r3));
        }
        return Some((a * 0.3048, r));
    }
    let (part, rest) = fraction(rest).unwrap_or((0.0, rest));
    let r = rest.strip_prefix(['"', '”', '″'])?;
    Some(((a + part) * 0.0254, r))
}

/// The fraction of an inch after the whole ones: ` 1/2`, `-3/8`.
fn fraction(s: &str) -> Option<(f64, &str)> {
    let (n, r) = number(s.trim_start_matches([' ', '-']))?;
    let (d, r) = number(r.strip_prefix('/')?)?;
    (n < d && d <= 128.0).then_some((n / d, r))
}

/// A length written alone in a cell, in its own unit, or in metres when it has feet marks.
pub fn length(s: &str) -> Option<f64> {
    let t = s.trim();
    if let Some((v, rest)) = feet_inches(t) {
        return rest.trim().is_empty().then_some(v);
    }
    let (v, rest) = number(t)?;
    matches!(rest.trim(), "" | "m" | "mm" | "cm" | "m." | "in").then_some(v)
}

/// Width and height of a door or window in metres from a name or a tag: `0.90x2.10`,
/// `900 x 2100`, `90X210`, `36x80`, `3'-0" x 6'-8"`, `3068`, `W-1200`. `measured` is the width on
/// the drawing, which settles what the numbers' unit is.
pub fn opening_size(text: &str, measured: f64, door: bool) -> (Option<f64>, Option<f64>) {
    let close = |w: f64| (w - measured).abs() <= 0.12 * measured.max(0.3) + 0.03;
    let good_height = |h: f64| if door { (1.7..=3.6).contains(&h) } else { (0.25..=4.0).contains(&h) };
    let t: String = text.chars().take(120).collect();
    let starts: Vec<usize> = {
        let mut prev = false;
        t.char_indices()
            .filter_map(|(i, c)| {
                let s = c.is_ascii_digit() && !prev;
                prev = c.is_ascii_digit() || matches!(c, '.' | ',');
                s.then_some(i)
            })
            .collect()
    };
    let times = |r: &str| -> Option<usize> {
        let u = r.trim_start();
        let c = u.chars().next()?;
        matches!(c, 'x' | 'X' | '*' | '×').then(|| r.len() - u.len() + c.len_utf8())
    };
    for i in &starts {
        let Some(s) = t.get(*i..) else { continue };
        if let Some((w, rest)) = feet_inches(s)
            && let Some(k) = times(rest)
            && let Some((h, _)) = feet_inches(rest.get(k..).unwrap_or("").trim_start())
            && close(w)
            && good_height(h)
        {
            return (Some(w), Some(h));
        }
        if let Some((a, rest)) = number(s)
            && let Some(k) = times(rest)
            && let Some((b, _)) = number(rest.get(k..).unwrap_or("").trim_start())
        {
            for u in [1.0, 0.01, 0.001, 0.0254, 0.3048] {
                if close(a * u) && good_height(b * u) {
                    return (Some(a * u), Some(b * u));
                }
            }
        }
    }
    for i in &starts {
        let Some((v, _)) = t.get(*i..).and_then(number) else { continue };
        // 3068: three feet no inches by six feet eight.
        if v.fract() == 0.0 && (1000.0..10000.0).contains(&v) {
            let d = |p: f64| (v / p).floor() % 10.0;
            let (w, h) = ((d(1000.0) * 12.0 + d(100.0)) * 0.0254, (d(10.0) * 12.0 + d(1.0)) * 0.0254);
            if close(w) && good_height(h) && (door || h > 0.5) {
                return (Some(w), Some(h));
            }
        }
        for u in [1.0, 0.01, 0.001, 0.0254] {
            if close(v * u) {
                return (Some(v * u), None);
            }
        }
    }
    (None, None)
}

/// The way a window opens, from the text of a schedule.
pub fn window_kind(text: &str) -> Option<OpeningKind> {
    let w = words(text);
    let any = |k: &[&str]| w.iter().any(|x| k.iter().any(|y| x.starts_with(y)));
    let slides = any(&["slid", "corred", "coulis", "schieb", "correr", "scorrev"]);
    if slides && any(&["door", "puerta", "porte", "tur", "porta"]) {
        Some(OpeningKind::GlassSlider)
    } else if slides {
        Some(OpeningKind::SlidingWindow)
    } else if any(&["fixed", "fijo", "fija", "fixe", "festverglas", "fixo", "fisso", "fissa"]) {
        Some(OpeningKind::FixedWindow)
    } else if any(&["awning", "hopper", "proyect", "bascul", "vasistas", "kipp", "maxim"]) {
        Some(OpeningKind::AwningWindow)
    } else if any(&["casement", "abatible", "batiente", "battant", "drehf", "abrir"]) {
        Some(OpeningKind::Window)
    } else {
        None
    }
}

/// An area written in a room, in square metres: `15.5 m2`, `167 sq ft`.
pub fn area_text(text: &str) -> Option<f64> {
    let low = text.to_lowercase().replace('²', "2");
    let (v, _) = low.char_indices().find(|(_, c)| c.is_ascii_digit()).and_then(|(i, _)| low.get(i..)).and_then(number)?;
    let w = format!(" {} ", fold(&low));
    let any = |k: &[&str]| k.iter().any(|k| w.contains(k));
    if any(&[" sq ft", " sqft", " sf ", " ft2", "sq feet"]) {
        Some(v * 0.09290304)
    } else if any(&[" m2", "m2 ", " mts2", " sq m", " sqm", " qm "]) {
        Some(v)
    } else {
        None
    }
}

/// A finished level written on the plan, in the unit of the text: `+0.15`, `N.P.T. +2.80`,
/// `FFL 100.00`. Only texts with a sign or a level word count.
pub fn elevation_text(text: &str) -> Option<f64> {
    let t = text.trim();
    if t.len() > 24 {
        return None;
    }
    let w = format!(" {} ", fold(t));
    let word = [" npt ", " n p t ", " ffl ", " fl ", " nivel ", " level ", " el ", " elev ", " okff ", " n "].iter().any(|k| w.contains(k));
    let i = t.char_indices().find(|(_, c)| c.is_ascii_digit()).map(|(i, _)| i)?;
    let head = t.get(..i)?.trim_end();
    let sign = if head.ends_with(['-', '−']) { -1.0 } else { 1.0 };
    let signed = head.ends_with(['+', '-', '−', '±']);
    let (v, rest) = number(t.get(i..)?)?;
    let bare = rest.trim().is_empty() || matches!(rest.trim(), "m" | "mm" | "cm" | "m.");
    (bare && (signed && (head.len() <= 4 || word) || word && t.contains(['.', ',']))).then_some(sign * v)
}

/// A wall thickness in a layer or block name, metres: `WALL-200`, `MURO 15`, `A-WALL-6IN`.
pub fn thickness_in_name(name: &str) -> Option<f64> {
    let w = words(name);
    w.iter().filter_map(|x| x.parse::<f64>().ok()).find_map(|v| match v {
        v if (60.0..=600.0).contains(&v) => Some(v * 0.001),
        v if (6.0..=60.0).contains(&v) => Some(v * 0.01),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layers_are_told_by_their_most_precise_word() {
        for (name, role) in [
            ("A-WALL", LayerRole::Wall),
            ("MUROS", LayerRole::Wall),
            ("Wände", LayerRole::Wall),
            ("A-WALL-PATT", LayerRole::Pattern),
            ("A-DOOR-IDEN", LayerRole::Annotation),
            ("Puertas y ventanas", LayerRole::Window),
            ("A-FLOR-STRS", LayerRole::Stair),
            ("A-FLOR-PATT", LayerRole::Pattern),
            ("A-FLOR-FIXT", LayerRole::Fixture),
            ("A-FURN-SOFT", LayerRole::Soft),
            ("plan|A-GLAZ", LayerRole::Window),
            ("P-SANR", LayerRole::Drain),
            ("M-DUCT-SUPP", LayerRole::Supply),
            ("M-DUCT-RETN", LayerRole::Return),
            ("0", LayerRole::Unknown),
        ] {
            assert_eq!(layer_role(name), role, "{name}");
        }
    }

    #[test]
    fn blocks_are_told_by_name_in_several_languages() {
        for (name, id) in [
            ("BED-1800-2100", "bed.double"),
            ("Cama Doble 160", "bed.double"),
            ("SINGLE BED", "bed.single"),
            ("OUTSOFA-2300", "sofa"),
            ("SIDETABLE", "table.side"),
            ("Bathroom Sink", "@sink"),
            ("Kühlschrank", "refrigerator"),
            ("inodoro_01", "toilet"),
            ("NIGHTSTAND-450", "nightstand"),
            ("LOUNGER", "lounger"),
            ("LOUNGE", "chair.lounge"),
            ("Waschbecken", "basin"),
            ("DOOR_900", "@door"),
            ("Puerta corrediza 1.60", "@slide"),
            ("dining chair", "chair.dining"),
            ("Office Chair", "chair.office"),
        ] {
            assert_eq!(block_kind(name), Some(id), "{name}");
        }
        assert_eq!(block_kind("A$C4F2"), None);
    }

    #[test]
    fn rooms_and_storeys_are_named_in_several_languages() {
        for (t, r) in [
            ("BEDROOM 1", R::Bedroom),
            ("BAÑO", R::Bathroom),
            ("Küche", R::Kitchen),
            ("Salle de bains", R::Bathroom),
            ("GUEST WC", R::Wc),
            ("PLANT ROOM", R::Plant),
            ("Área de serviço", R::Laundry),
        ] {
            assert_eq!(room_kind(t), Some(r), "{t}");
        }
        assert_eq!(room_kinds("LIVING, DINING AND KITCHEN"), vec![R::Living, R::Kitchen, R::Dining]);
        assert_eq!(room_kind("167 sq ft"), None);
        for (t, s) in [
            ("GROUND FLOOR PLAN", (0, false)),
            ("Level 2", (2, true)),
            ("SEGUNDO PISO", (2, true)),
            ("1er étage", (1, false)),
            ("Planta baja", (0, false)),
            ("2ND FLOOR", (2, true)),
            ("BASEMENT", (-1, false)),
        ] {
            assert_eq!(storey(t), Some(s), "{t}");
        }
        assert_eq!(storey("KITCHEN"), None);
    }

    #[test]
    fn one_plan_may_stand_for_several_storeys() {
        for (t, typical, span) in [
            ("TYPICAL FLOOR", true, None),
            ("LEVELS 2-5", false, Some((2, 5))),
            ("PLANTA TIPO (2-4)", true, Some((2, 4))),
            ("PISOS 2 AL 6", false, Some((2, 6))),
            ("LEVEL 2 TO 4", false, Some((2, 4))),
            ("2ND TO 5TH FLOOR PLAN", false, Some((2, 5))),
            ("LEVELS 2, 3 AND 4", false, Some((2, 4))),
            ("FLOORS 3 & 4", false, Some((3, 4))),
            // None of these.
            ("LEVEL 2", false, None),
            ("LEVEL 2 - 1:100", false, None),
            ("LEVEL 1 SCALE 1:50", false, None),
            ("LEVEL 2 +3.20", false, None),
            ("GROUND FLOOR 1/50", false, None),
            ("LEVELS 5-2", false, None),
            ("9999999999 LEVELS 2-99999999999", false, None),
            ("", false, None),
        ] {
            assert_eq!(several(t), Several { typical, span }, "{t}");
        }
        assert!(is_shaft("ELEVATOR") && is_shaft("Ducto sanitario") && is_shaft("PIPE SHAFT") && !is_shaft("LIVING ROOM"));
    }

    #[test]
    fn sizes_are_read_in_any_unit() {
        let near = |got: (Option<f64>, Option<f64>), w: f64, h: Option<f64>| {
            assert!(got.0.is_some_and(|g| (g - w).abs() < 0.005), "{got:?}");
            assert_eq!(got.1.is_some(), h.is_some(), "{got:?}");
            if let (Some(a), Some(b)) = (got.1, h) {
                assert!((a - b).abs() < 0.005, "{got:?}");
            }
        };
        near(opening_size("P 0.90x2.10", 0.9, true), 0.9, Some(2.1));
        near(opening_size("90X210", 0.9, true), 0.9, Some(2.1));
        near(opening_size("900 x 2100", 0.9, true), 0.9, Some(2.1));
        near(opening_size("36x80", 0.914, true), 0.9144, Some(2.032));
        near(opening_size("3068", 0.914, true), 0.9144, Some(2.032));
        near(opening_size("3'-0\" x 6'-8\"", 0.914, true), 0.9144, Some(2.032));
        near(opening_size("7'-2 1/2\" x 5'-11\"", 2.2, false), 2.1971, Some(1.8034));
        near(opening_size("35-1/2\" x 47 3/4\"", 0.9, false), 0.9017, Some(1.21285));
        near(opening_size("DOOR_900", 0.9, true), 0.9, None);
        assert_eq!(window_kind("Sliding glass door"), Some(OpeningKind::GlassSlider));
        assert_eq!(window_kind("Ventana corrediza"), Some(OpeningKind::SlidingWindow));
        assert_eq!(window_kind("Dual low-E, obscure"), None);
        assert_eq!(opening_size("W1", 1.2, false), (None, None));
        assert!(area_text("167 sq ft").is_some_and(|a| (a - 15.515).abs() < 0.01));
        assert_eq!(area_text("12,5 m²"), Some(12.5));
        assert_eq!(elevation_text("N.P.T. +0.15"), Some(0.15));
        assert_eq!(elevation_text("-0.20"), Some(-0.2));
        assert_eq!(elevation_text("BEDROOM 1"), None);
        assert!(is_mark("W1") && is_mark("D-03") && !is_mark("BEDROOM 1") && !is_mark("12"));
        assert_eq!(plain_mtext("{\\fArial|b1;LIVING}\\PROOM"), "LIVING\nROOM");
    }
}
