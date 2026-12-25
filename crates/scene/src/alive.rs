//! A sign of life in the middle of long work. The browser's engine has one thread: while it makes the 3D
//! scene, compiles shaders or writes a file it answers nothing, and on a very busy computer that takes as
//! long as if it had stopped. The host hears of every step here and can tell the two apart.

use std::sync::OnceLock;

static HEARS: OnceLock<fn()> = OnceLock::new();

/// Who hears of the steps (the first one stays). It is called often: it should tell only now and then.
pub fn hear(f: fn()) {
    let _ = HEARS.set(f);
}

/// One more step of long work is done.
#[inline]
pub fn alive() {
    if let Some(f) = HEARS.get() {
        f();
    }
}
