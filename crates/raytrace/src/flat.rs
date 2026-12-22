//! Numbers one after another: the form in which a scene made ready to render goes from the worker
//! that made it to those that use it. It is written and read in small pieces, so that nobody holds
//! it twice.

use crate::Error;
use crate::simd::F4;

/// Where the bytes come from: a file, or memory of the page that a worker has no view of.
pub trait Source {
    /// Fill `into` with the next bytes; false when there are not as many.
    fn read(&mut self, into: &mut [u8]) -> bool;
}

impl Source for &[u8] {
    fn read(&mut self, into: &mut [u8]) -> bool {
        let Some((now, rest)) = self.split_at_checked(into.len()) else { return false };
        into.copy_from_slice(now);
        *self = rest;
        true
    }
}

const PIECE: usize = 1 << 16;

/// Writes in pieces, or only counts.
pub(crate) struct Writer<'a> {
    piece: Vec<u8>,
    out: &'a mut dyn FnMut(&[u8]),
}

impl Writer<'_> {
    pub fn new(out: &mut dyn FnMut(&[u8])) -> Writer<'_> {
        Writer { piece: Vec::with_capacity(PIECE + 64), out }
    }
    pub fn bytes(&mut self, b: &[u8]) {
        self.piece.extend(b);
        if self.piece.len() >= PIECE {
            self.end();
        }
    }
    pub fn end(&mut self) {
        (self.out)(&self.piece);
        self.piece.clear();
    }
    /// How many follow, as a whole number of 32 bits.
    pub fn count(&mut self, n: usize) {
        self.u32(u32::try_from(n).unwrap_or(u32::MAX));
    }
    pub fn u32(&mut self, v: u32) {
        self.bytes(&v.to_le_bytes());
    }
    pub fn f32s(&mut self, v: &[f32]) {
        v.iter().for_each(|x| self.bytes(&x.to_le_bytes()));
    }
    pub fn f4s(&mut self, v: &[F4]) {
        v.iter().for_each(|x| self.f32s(&x.array()));
    }
    pub fn u32s(&mut self, v: &[u32]) {
        v.iter().for_each(|x| self.u32(*x));
    }
}

/// Reads what a [`Writer`] wrote.
pub(crate) struct Reader<'a> {
    source: &'a mut dyn Source,
    piece: Vec<u8>,
}

fn bad() -> Error {
    Error::Bytes("not a prepared scene")
}

impl Reader<'_> {
    pub fn new(source: &mut dyn Source) -> Reader<'_> {
        Reader { source, piece: vec![0; PIECE] }
    }
    fn array<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        let mut b = [0; N];
        if self.source.read(&mut b) { Ok(b) } else { Err(bad()) }
    }
    pub fn u32(&mut self) -> Result<u32, Error> {
        Ok(u32::from_le_bytes(self.array()?))
    }
    pub fn f32(&mut self) -> Result<f32, Error> {
        Ok(f32::from_le_bytes(self.array()?))
    }
    pub fn count(&mut self) -> Result<usize, Error> {
        Ok(self.u32()? as usize)
    }
    pub fn bytes(&mut self) -> Result<Vec<u8>, Error> {
        let n = self.count()?;
        self.list::<1, u8>(n, |b| b[0])
    }
    /// `n` things of `N` bytes. Memory is taken as they come, not as they are announced.
    pub fn list<const N: usize, T>(&mut self, n: usize, make: impl Fn(&[u8; N]) -> T) -> Result<Vec<T>, Error> {
        let most = PIECE / N;
        let mut out = Vec::with_capacity(n.min(most));
        while out.len() < n {
            let now = (n - out.len()).min(most);
            let piece = self.piece.get_mut(..now * N).ok_or_else(bad)?;
            if !self.source.read(piece) {
                return Err(bad());
            }
            if out.len() == most {
                // It goes on: as long as it says, now that some of it is there.
                out.reserve_exact((n - out.len()).min(most << 12));
            }
            out.extend(piece.as_chunks::<N>().0.iter().map(&make));
        }
        Ok(out)
    }
    pub fn u32s<const K: usize, const N: usize>(&mut self, n: usize) -> Result<Vec<[u32; K]>, Error> {
        self.list::<N, _>(n, words)
    }
}

/// The numbers of a thing of `N` = 4 `K` bytes.
#[inline]
pub(crate) fn words<const K: usize, const N: usize>(b: &[u8; N]) -> [u32; K] {
    let mut out = [0; K];
    out.iter_mut().zip(b.as_chunks::<4>().0).for_each(|(a, b)| *a = u32::from_le_bytes(*b));
    out
}

/// Four numbers from place `at` of a list of them.
#[inline]
pub(crate) fn four(w: &[u32], at: usize) -> F4 {
    F4::new([0, 1, 2, 3].map(|k| f32::from_bits(w.get(at + k).copied().unwrap_or(0))))
}
