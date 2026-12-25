//! JSON has no undefined or infinite numbers, and `serde_json` writes `null` for them, which nobody
//! can read as a number again: a drawing with one could be kept, and never opened. The reader of
//! files and the commands let none in, but a drawing must never depend on that to be kept. So they
//! are written as 0, as in drawing files, and count as 0 in the digest.

use serde::ser::*;

/// A value whose undefined and infinite numbers are written as 0.
pub(crate) struct Numbers<'a, T: ?Sized>(pub(crate) &'a T);

impl<T: Serialize + ?Sized> Serialize for Numbers<'_, T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(With(s))
    }
}

/// `v`, or 0 when it is undefined or infinite.
pub(crate) fn number(v: f64) -> f64 {
    if v.is_finite() { v } else { 0.0 }
}

struct With<S>(S);

macro_rules! same {
    ($($name:ident($($arg:ident: $t:ty),*);)*) => {
        $(fn $name(self, $($arg: $t),*) -> Result<S::Ok, S::Error> { self.0.$name($($arg),*) })*
    };
}
macro_rules! lists {
    ($($name:ident($($arg:ident: $t:ty),*) -> $kind:ident;)*) => {
        $(fn $name(self, $($arg: $t),*) -> Result<With<S::$kind>, S::Error> { self.0.$name($($arg),*).map(With) })*
    };
}

impl<S: Serializer> Serializer for With<S> {
    type Ok = S::Ok;
    type Error = S::Error;
    type SerializeSeq = With<S::SerializeSeq>;
    type SerializeTuple = With<S::SerializeTuple>;
    type SerializeTupleStruct = With<S::SerializeTupleStruct>;
    type SerializeTupleVariant = With<S::SerializeTupleVariant>;
    type SerializeMap = With<S::SerializeMap>;
    type SerializeStruct = With<S::SerializeStruct>;
    type SerializeStructVariant = With<S::SerializeStructVariant>;

    same! {
        serialize_bool(v: bool);
        serialize_i8(v: i8);
        serialize_i16(v: i16);
        serialize_i32(v: i32);
        serialize_i64(v: i64);
        serialize_i128(v: i128);
        serialize_u8(v: u8);
        serialize_u16(v: u16);
        serialize_u32(v: u32);
        serialize_u64(v: u64);
        serialize_u128(v: u128);
        serialize_char(v: char);
        serialize_str(v: &str);
        serialize_bytes(v: &[u8]);
        serialize_none();
        serialize_unit();
        serialize_unit_struct(name: &'static str);
        serialize_unit_variant(name: &'static str, i: u32, variant: &'static str);
    }
    lists! {
        serialize_seq(n: Option<usize>) -> SerializeSeq;
        serialize_tuple(n: usize) -> SerializeTuple;
        serialize_tuple_struct(name: &'static str, n: usize) -> SerializeTupleStruct;
        serialize_tuple_variant(name: &'static str, i: u32, variant: &'static str, n: usize) -> SerializeTupleVariant;
        serialize_map(n: Option<usize>) -> SerializeMap;
        serialize_struct(name: &'static str, n: usize) -> SerializeStruct;
        serialize_struct_variant(name: &'static str, i: u32, variant: &'static str, n: usize) -> SerializeStructVariant;
    }
    fn serialize_f32(self, v: f32) -> Result<S::Ok, S::Error> {
        self.0.serialize_f32(if v.is_finite() { v } else { 0.0 })
    }
    fn serialize_f64(self, v: f64) -> Result<S::Ok, S::Error> {
        self.0.serialize_f64(number(v))
    }
    fn serialize_some<T: Serialize + ?Sized>(self, v: &T) -> Result<S::Ok, S::Error> {
        self.0.serialize_some(&Numbers(v))
    }
    fn serialize_newtype_struct<T: Serialize + ?Sized>(self, name: &'static str, v: &T) -> Result<S::Ok, S::Error> {
        self.0.serialize_newtype_struct(name, &Numbers(v))
    }
    fn serialize_newtype_variant<T: Serialize + ?Sized>(self, name: &'static str, i: u32, variant: &'static str, v: &T) -> Result<S::Ok, S::Error> {
        self.0.serialize_newtype_variant(name, i, variant, &Numbers(v))
    }
    fn is_human_readable(&self) -> bool {
        self.0.is_human_readable()
    }
}

macro_rules! items {
    ($($kind:ident $name:ident($($key:ident)?);)*) => { $(
        impl<S: $kind> $kind for With<S> {
            type Ok = S::Ok;
            type Error = S::Error;
            fn $name<T: Serialize + ?Sized>(&mut self, $($key: &'static str,)? v: &T) -> Result<(), S::Error> {
                self.0.$name($($key,)? &Numbers(v))
            }
            fn end(self) -> Result<S::Ok, S::Error> {
                self.0.end()
            }
        }
    )* };
}

items! {
    SerializeSeq serialize_element();
    SerializeTuple serialize_element();
    SerializeTupleStruct serialize_field();
    SerializeTupleVariant serialize_field();
    SerializeStruct serialize_field(key);
    SerializeStructVariant serialize_field(key);
}

impl<S: SerializeMap> SerializeMap for With<S> {
    type Ok = S::Ok;
    type Error = S::Error;
    fn serialize_key<T: Serialize + ?Sized>(&mut self, k: &T) -> Result<(), S::Error> {
        self.0.serialize_key(k)
    }
    fn serialize_value<T: Serialize + ?Sized>(&mut self, v: &T) -> Result<(), S::Error> {
        self.0.serialize_value(&Numbers(v))
    }
    fn end(self) -> Result<S::Ok, S::Error> {
        self.0.end()
    }
}
