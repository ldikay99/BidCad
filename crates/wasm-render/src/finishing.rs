//! What the page needs to finish pictures on the card (also in `bidcad-wasm-trace`).

use bidcad_doc::Grade3d;
use bidcad_raytrace::finish::card::{Plan, Step};
use bidcad_raytrace::finish::{Needs, recipe_words};
use wasm_bindgen::prelude::*;

/// The kernels that finish pictures; their names are those of the steps of a [`FinishPlan`], in order.
#[wasm_bindgen(js_name = finishSource)]
pub fn finish_source() -> String {
    bidcad_raytrace::finish::card::shader()
}

/// A grade (JSON) as the kernels read it: first which maps it needs (1 the light around, 2 the small picture,
/// 4 the glow), then what goes into the buffer `recipe`. Empty: it changes nothing, unless `always`.
#[wasm_bindgen(js_name = finishRecipe)]
pub fn finish_recipe(grade: &str, seed: u32, always: bool) -> Vec<u32> {
    recipe_words(&Grade3d::read(grade), seed, always)
}

/// The steps that make a picture of this size. Each is a row of 19 numbers: its kernel, 16 settings, groups
/// across and down.
#[wasm_bindgen]
pub struct FinishPlan(Plan);

#[wasm_bindgen]
impl FinishPlan {
    #[wasm_bindgen(constructor)]
    pub fn new(width: u32, height: u32) -> FinishPlan {
        FinishPlan(Plan::new(width, height))
    }

    /// Rows of four numbers that the buffer `small` needs.
    #[wasm_bindgen(getter)]
    pub fn rows(&self) -> u32 {
        self.0.rows
    }

    /// First, once for a light: the small picture. `held`: the first row of the light that is on the card.
    pub fn shrink(&self, from: u32, to: u32, held: u32) -> Vec<u32> {
        self.0.shrink(from, to, held).words().to_vec()
    }

    /// Then the maps asked for, each once for a light.
    pub fn maps(&self, needs: u32) -> Vec<u32> {
        let needs = Needs { around: needs & 1 != 0, small: needs & 2 != 0, glow: needs & 4 != 0 };
        self.0.maps(needs).iter().flat_map(Step::words).collect()
    }

    /// The picture, for every change of the grade.
    pub fn finish(&self, from: u32, to: u32, held: u32) -> Vec<u32> {
        self.0.finish(from, to, held).words().to_vec()
    }
}
