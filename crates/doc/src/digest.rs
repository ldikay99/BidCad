//! A 64-bit digest of a drawing's content: two drawings with the same content have the same number,
//! on every computer and in every build, whatever happened before.
//!
//! - Nothing in it depends on the order of a map, on how the entity store is cut into chunks, on
//!   pointers or on the size of `usize`. Numbers count bit by bit; `-0.0` counts as `0.0`, because
//!   the two are the same place and JSON written by a browser does not keep the sign.
//! - It says that two states are the same, not who made them: it is no protection against somebody
//!   who wants to find a second drawing with the same number.
//! - It is cheap to follow: the entity store keeps the number of every object and chunk until that
//!   object or chunk changes ([`EntityStore::digest`]), and [`DigestCache`] those of blocks and of
//!   the file data BidCad does not model.
//!
//! What a drawing holds only while it is open (isolated objects, notes of the file reader) is not
//! part of it; see [`Drawing::digest`].
//!
//! **A stored digest must stay valid.** A new field of a serialized type changes the digest of every
//! drawing unless it is left out while it has its default (`skip_serializing_if`). The test
//! `the_digest_of_a_known_drawing_does_not_change` watches this.

use std::sync::Arc;

use serde::{Deserialize, Deserializer, Serialize, Serializer, ser};

use crate::foreign::Foreign;
use crate::{Block, Drawing, EntityStore, FromPlan3d, Scene3d, Storeys3d};

/// The digest of a drawing; written as 16 hexadecimal digits (JavaScript numbers cannot hold it).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Digest(pub u64);

impl std::fmt::Display for Digest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:016x}", self.0)
    }
}

impl std::str::FromStr for Digest {
    type Err = String;
    fn from_str(s: &str) -> Result<Digest, String> {
        let hex = s.len() == 16 && s.bytes().all(|b| b.is_ascii_hexdigit());
        hex.then(|| u64::from_str_radix(s, 16).ok()).flatten().map(Digest).ok_or_else(|| "a digest has 16 hexadecimal digits".to_string())
    }
}

impl Serialize for Digest {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Digest {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Digest, D::Error> {
        String::deserialize(d)?.parse().map_err(serde::de::Error::custom)
    }
}

const SEED: u64 = 0xcbf2_9ce4_8422_2325;
const MUL: u64 = 0x9e37_79b9_7f4a_7c15;
/// Marks between values, so that `[1], [2]` and `[1, 2]` differ.
const NONE: u64 = 0x6e6f_6e65;
const OPEN: u64 = 0x5b5b_5b5b;
const CLOSE: u64 = 0x5d5d_5d5d;

/// Mixes 64-bit words. Every step can be undone, so one changed word always changes the result.
#[derive(Clone, Copy, Debug)]
struct Mix(u64);

impl Mix {
    fn word(&mut self, w: u64) {
        let x = (self.0 ^ w).wrapping_mul(MUL);
        self.0 = (x ^ (x >> 32)).rotate_left(23);
    }
    fn bytes(&mut self, b: &[u8]) {
        self.word(b.len() as u64);
        let (words, rest) = b.as_chunks::<8>();
        for w in words {
            self.word(u64::from_le_bytes(*w));
        }
        if !rest.is_empty() {
            self.word(rest.iter().rev().fold(0, |a, x| a << 8 | u64::from(*x)));
        }
    }
    fn finish(mut self) -> u64 {
        self.word(SEED);
        self.word(MUL);
        self.0
    }
}

/// The digest of anything that can be serialized, from its fields' names and values.
pub fn digest_of<T: Serialize + ?Sized>(v: &T) -> u64 {
    let mut m = Mix(SEED);
    // Nothing in a drawing fails to serialize; if it ever does, it does so everywhere alike.
    if v.serialize(Walk(&mut m)).is_err() {
        m.word(NONE);
    }
    m.finish()
}

/// Several digests as one, in this order.
pub fn combine(parts: impl IntoIterator<Item = u64>) -> u64 {
    let mut m = Mix(SEED);
    let mut n = 0u64;
    for p in parts {
        m.word(p);
        n = n.wrapping_add(1);
    }
    m.word(n);
    m.finish()
}

/// A digest of a sequence that can be put together from those of its pieces, wherever it was cut:
/// a polynomial in [`Seq::BASE`] modulo the prime 2^61 - 1.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Seq {
    pub sum: u64,
    pub len: u64,
}

impl Seq {
    const P: u64 = (1 << 61) - 1;
    const BASE: u64 = 0x0b5a_1f6e_9c3d_2e47;

    fn mul(a: u64, b: u64) -> u64 {
        let m = u128::from(a) * u128::from(b);
        // Both parts are below 2^62: their sum fits.
        let r = (m as u64 & Self::P) + (m >> 61) as u64;
        if r >= Self::P { r - Self::P } else { r }
    }
    pub fn push(&mut self, item: u64) {
        let r = Self::mul(self.sum, Self::BASE) + item % Self::P;
        self.sum = if r >= Self::P { r - Self::P } else { r };
        self.len = self.len.wrapping_add(1);
    }
    pub fn append(&mut self, o: Seq) {
        let (mut pow, mut base, mut n) = (1, Self::BASE, o.len);
        while n > 0 {
            if n & 1 == 1 {
                pow = Self::mul(pow, base);
            }
            base = Self::mul(base, base);
            n >>= 1;
        }
        let r = Self::mul(self.sum, pow) + o.sum;
        self.sum = if r >= Self::P { r - Self::P } else { r };
        self.len = self.len.wrapping_add(o.len);
    }
    pub fn value(self) -> u64 {
        combine([self.sum, self.len])
    }
}

/// Digests of the parts of a drawing that are shared between its versions until they are edited.
/// Keeping it between two calls of [`Drawing::digest`] makes the second one cheap; it never changes
/// a result.
#[derive(Clone, Debug, Default)]
pub struct DigestCache {
    foreign: Option<(Arc<Foreign>, u64)>,
    from_plan: Option<(Arc<FromPlan3d>, u64)>,
    storeys: Option<(Arc<Storeys3d>, u64)>,
    /// In the order of the drawing's blocks.
    blocks: Vec<(String, Arc<Block>, u64)>,
}

/// The digest of `v`, from `seen` when it was worked out before.
fn cached<T: Serialize>(seen: &mut Option<(Arc<T>, u64)>, v: &Arc<T>) -> u64 {
    match seen {
        Some((s, d)) if Arc::ptr_eq(s, v) => *d,
        _ => {
            let d = digest_of(&**v);
            *seen = Some((v.clone(), d));
            d
        }
    }
}

impl DigestCache {
    fn blocks(&mut self, d: &Drawing) -> u64 {
        let mut old = std::mem::take(&mut self.blocks).into_iter().peekable();
        let mut names = Mix(SEED);
        for (key, b) in &d.blocks {
            // Both lists are in the order of the names: what is not there any more is passed over.
            while old.next_if(|(k, _, _)| k < key).is_some() {}
            let known = old.next_if(|(k, o, _)| k == key && Arc::ptr_eq(o, b));
            let entry = known.unwrap_or_else(|| {
                (
                    key.clone(),
                    b.clone(),
                    combine([digest_of(&**b), b.entities.digest(), digest_of(&b.array.as_ref().and_then(|a| a.editing.as_ref()))]),
                )
            });
            names.bytes(key.as_bytes());
            names.word(entry.2);
            self.blocks.push(entry);
        }
        names.finish()
    }
}

impl Drawing {
    /// The digest of everything a drawing keeps, its next free handle and an edit in place
    /// (REFEDIT) included. Isolated objects and the notes of the file reader are left out: they end
    /// when the drawing is closed.
    pub fn digest(&self, cache: &mut DigestCache) -> Digest {
        // Every field is named here, so a new one has to be decided on.
        let Drawing {
            header,
            foreign,
            layers,
            linetypes,
            text_styles,
            dim_styles,
            mleader_styles,
            table_styles,
            mline_styles,
            blocks: _,
            model,
            layouts,
            views,
            vports,
            ucss,
            layer_states,
            groups,
            plot_style_tables,
            page_setups,
            model_page,
            constraints,
            parametric,
            scales,
            materials3d,
            pictures3d,
            scene3d,
            handseed,
            hidden_objects: _,
            read_notes: _,
            refedit,
            skipped_records: _,
        } = self;
        let sheets = combine(layouts.iter().flat_map(|l| [digest_of(l), l.entities.digest()]));
        // The bytes of a picture have a number already.
        let pictures = combine(pictures3d.iter().flat_map(|p| [digest_of(&p.name), p.file.key()]));
        Digest(combine([
            digest_of(header),
            cached(&mut cache.foreign, foreign),
            digest_of(layers),
            digest_of(linetypes),
            digest_of(text_styles),
            digest_of(dim_styles),
            digest_of(mleader_styles),
            digest_of(table_styles),
            digest_of(mline_styles),
            cache.blocks(self),
            model.digest(),
            sheets,
            digest_of(views),
            digest_of(vports),
            digest_of(ucss),
            digest_of(layer_states),
            digest_of(groups),
            digest_of(plot_style_tables),
            digest_of(page_setups),
            combine(page_setups.iter().map(|p| digest_of(&p.extra))),
            digest_of(model_page),
            digest_of(constraints),
            digest_of(parametric),
            digest_of(scales),
            digest_of(materials3d),
            pictures,
            digest_of(&Scene3d { from_plan: None, storeys: None, ..scene3d.clone() }),
            scene3d.from_plan.as_ref().map_or(NONE, |f| cached(&mut cache.from_plan, f)),
            scene3d.storeys.as_ref().map_or(NONE, |s| cached(&mut cache.storeys, s)),
            *handseed,
            digest_of(refedit),
        ]))
    }
}

impl EntityStore {
    /// The digest of the objects in draw order, however they are cut into chunks. The store keeps
    /// what it worked out, so the next call only looks at what changed.
    pub fn digest(&self) -> u64 {
        self.sequence().value()
    }
}

/// Never made: writing into a number cannot fail.
#[derive(Debug)]
struct Never;

impl std::fmt::Display for Never {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("not serializable")
    }
}
impl std::error::Error for Never {}
impl ser::Error for Never {
    fn custom<T: std::fmt::Display>(_: T) -> Self {
        Never
    }
}

/// A serializer that writes into a [`Mix`].
struct Walk<'a>(&'a mut Mix);

type R = Result<(), Never>;

impl Walk<'_> {
    fn put(self, w: u64) -> R {
        self.0.word(w);
        Ok(())
    }
}

macro_rules! ints {
    ($($name:ident: $t:ty),*) => { $(fn $name(self, v: $t) -> R { self.put(v as i64 as u64) })* };
}

impl<'a> Serializer for Walk<'a> {
    type Ok = ();
    type Error = Never;
    type SerializeSeq = Walk<'a>;
    type SerializeTuple = Walk<'a>;
    type SerializeTupleStruct = Walk<'a>;
    type SerializeTupleVariant = Walk<'a>;
    type SerializeMap = Walk<'a>;
    type SerializeStruct = Walk<'a>;
    type SerializeStructVariant = Walk<'a>;

    ints!(serialize_i8: i8, serialize_i16: i16, serialize_i32: i32, serialize_i64: i64, serialize_u8: u8, serialize_u16: u16,
        serialize_u32: u32, serialize_u64: u64);

    fn serialize_bool(self, v: bool) -> R {
        self.put(u64::from(v))
    }
    fn serialize_f32(self, v: f32) -> R {
        self.serialize_f64(f64::from(v))
    }
    fn serialize_f64(self, v: f64) -> R {
        // One zero and one "not a number"; every other value as it is.
        self.put(if v == 0.0 || !v.is_finite() { 0 } else { v.to_bits() })
    }
    fn serialize_char(self, v: char) -> R {
        self.put(u64::from(u32::from(v)))
    }
    fn serialize_str(self, v: &str) -> R {
        self.serialize_bytes(v.as_bytes())
    }
    fn serialize_bytes(self, v: &[u8]) -> R {
        self.0.bytes(v);
        Ok(())
    }
    fn serialize_none(self) -> R {
        self.put(NONE)
    }
    fn serialize_some<T: Serialize + ?Sized>(self, v: &T) -> R {
        v.serialize(self)
    }
    fn serialize_unit(self) -> R {
        self.put(NONE)
    }
    fn serialize_unit_struct(self, _: &'static str) -> R {
        self.put(NONE)
    }
    fn serialize_unit_variant(self, _: &'static str, _: u32, variant: &'static str) -> R {
        self.serialize_str(variant)
    }
    fn serialize_newtype_struct<T: Serialize + ?Sized>(self, _: &'static str, v: &T) -> R {
        v.serialize(self)
    }
    fn serialize_newtype_variant<T: Serialize + ?Sized>(self, _: &'static str, _: u32, variant: &'static str, v: &T) -> R {
        self.0.bytes(variant.as_bytes());
        v.serialize(self)
    }
    fn serialize_seq(self, _: Option<usize>) -> Result<Walk<'a>, Never> {
        self.0.word(OPEN);
        Ok(self)
    }
    fn serialize_tuple(self, _: usize) -> Result<Walk<'a>, Never> {
        self.serialize_seq(None)
    }
    fn serialize_tuple_struct(self, _: &'static str, _: usize) -> Result<Walk<'a>, Never> {
        self.serialize_seq(None)
    }
    fn serialize_tuple_variant(self, _: &'static str, _: u32, variant: &'static str, _: usize) -> Result<Walk<'a>, Never> {
        self.0.bytes(variant.as_bytes());
        self.serialize_seq(None)
    }
    fn serialize_map(self, _: Option<usize>) -> Result<Walk<'a>, Never> {
        self.serialize_seq(None)
    }
    fn serialize_struct(self, _: &'static str, _: usize) -> Result<Walk<'a>, Never> {
        self.serialize_seq(None)
    }
    fn serialize_struct_variant(self, _: &'static str, _: u32, variant: &'static str, _: usize) -> Result<Walk<'a>, Never> {
        self.0.bytes(variant.as_bytes());
        self.serialize_seq(None)
    }
}

macro_rules! items {
    ($($tr:ident $f:ident),*) => { $(impl ser::$tr for Walk<'_> {
        type Ok = ();
        type Error = Never;
        fn $f<T: Serialize + ?Sized>(&mut self, v: &T) -> R {
            v.serialize(Walk(self.0))
        }
        fn end(self) -> R {
            self.put(CLOSE)
        }
    })* };
}
items!(SerializeSeq serialize_element, SerializeTuple serialize_element, SerializeTupleStruct serialize_field, SerializeTupleVariant serialize_field);

macro_rules! fields {
    ($($tr:ident),*) => { $(impl ser::$tr for Walk<'_> {
        type Ok = ();
        type Error = Never;
        fn serialize_field<T: Serialize + ?Sized>(&mut self, name: &'static str, v: &T) -> R {
            self.0.bytes(name.as_bytes());
            v.serialize(Walk(self.0))
        }
        fn end(self) -> R {
            self.put(CLOSE)
        }
    })* };
}
fields!(SerializeStruct, SerializeStructVariant);

impl ser::SerializeMap for Walk<'_> {
    type Ok = ();
    type Error = Never;
    fn serialize_key<T: Serialize + ?Sized>(&mut self, k: &T) -> R {
        k.serialize(Walk(self.0))
    }
    fn serialize_value<T: Serialize + ?Sized>(&mut self, v: &T) -> R {
        v.serialize(Walk(self.0))
    }
    fn end(self) -> R {
        self.put(CLOSE)
    }
}

#[cfg(test)]
mod tests {
    use bidcad_geom::Vec3;

    use super::*;
    use crate::{Circle, Common, Entity, EntityKind, Handle, Line, Space};

    fn drawing(n: u32) -> Drawing {
        let mut d = Drawing::new_metric();
        for i in 0..n {
            let a = Vec3::new(f64::from(i) * 0.1, 1.0, 0.0);
            d.add(&Space::Model, Common::default(), EntityKind::Line(Line { a, b: Vec3::ZERO })).unwrap();
        }
        d
    }

    fn fresh(d: &Drawing) -> Digest {
        // Through a store that never kept anything.
        let mut other = d.clone();
        other.model = d.model.iter().map(|e| (**e).clone()).collect::<Vec<_>>().into_iter().fold(EntityStore::new(), |mut s, e| {
            s.push(e);
            s
        });
        other.digest(&mut DigestCache::default())
    }

    #[test]
    fn what_is_kept_is_what_is_worked_out_anew() {
        let (mut d, mut cache) = (drawing(5000), DigestCache::default());
        let first = d.digest(&mut cache);
        assert_eq!(first, fresh(&d));
        let hs: Vec<Handle> = d.model.iter().map(|e| e.handle).collect();
        let steps: [&dyn Fn(&mut Drawing); 6] = [
            &|d| _ = d.modify_entity(hs[2500], |e| e.common.layer = "A".into()),
            &|d| _ = d.model.remove(hs[1]),
            &|d| {
                // Cuts a chunk in two.
                let run = (0..1500).map(|i| {
                    Arc::new(Entity {
                        handle: Handle(90_000 + i),
                        common: Common::default(),
                        kind: EntityKind::Circle(Circle { center: Vec3::ZERO, radius: 1.0 }),
                    })
                });
                assert!(d.model.insert_run(Some(hs[700]), run.collect()));
            },
            &|d| {
                _ = d.model.replace(Entity {
                    handle: hs[9],
                    common: Common::default(),
                    kind: EntityKind::Circle(Circle { center: Vec3::ZERO, radius: 2.0 }),
                })
            },
            &|d| d.layers[0].locked = true,
            &|d| d.handseed += 1,
        ];
        let mut seen = vec![first];
        for step in steps {
            step(&mut d);
            let now = d.digest(&mut cache);
            assert_eq!(now, fresh(&d));
            assert!(!seen.contains(&now));
            seen.push(now);
        }
    }

    #[test]
    fn the_order_and_the_sign_of_zero() {
        let mut a = drawing(2);
        let hs: Vec<Handle> = a.model.iter().map(|e| e.handle).collect();
        let was = fresh(&a);
        a.modify_entity(hs[0], |e| {
            if let EntityKind::Line(l) = &mut e.kind {
                l.b.x = -0.0
            }
        })
        .unwrap();
        assert_eq!(fresh(&a), was);
        let e = a.model.remove(hs[0]).unwrap();
        a.model.push((*e).clone());
        assert_ne!(fresh(&a), was);
    }

    /// Digests are stored with every record. If this fails, those of all stored drawings are wrong:
    /// leave the new field out while it has its default (`skip_serializing_if`), or give the records
    /// a new format and keep the way to work out the old digest.
    #[test]
    fn the_digest_of_a_known_drawing_does_not_change() {
        assert_eq!(fresh(&drawing(3)).to_string(), "1847fea462929ea2");
    }
}
