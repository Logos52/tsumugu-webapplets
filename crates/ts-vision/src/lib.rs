//! Recognises an everyday object in a photo, on the device.
//!
//! [`Model::load`] reads a TFLite file, [`Model::begin`] takes a photo, and [`Model::step`] works
//! on it in small pieces until it has a probability for each class of the model. The crate has no
//! dependencies and supports the operators of the file in `packs/vision`.

mod flat;
mod graph;
mod kernel;
mod lanes;
mod photo;
#[cfg(test)]
mod tests;

use std::ops::Range;

use graph::{Graph, Step, Work};
use photo::Photo;

/// Most work between two calls of `go_on`, counted in multiplications. With vector instructions
/// this takes well under a tenth of a millisecond on a laptop, and without them about half of one.
const PIECE: usize = 1 << 19;

/// Bytes after the end of each tensor, so that the inner loops can always read and write sixteen.
const SPARE: usize = 16;

/// A model file that is ready to use.
pub struct Model {
    graph: Graph,
    labels: Vec<String>,
}

/// One photo that is being looked at.
pub struct Pass {
    photo: Photo,
    /// The bytes of the tensors that are in use now. The others are empty.
    tensors: Vec<Vec<u8>>,
    /// Number of finished steps. The photo itself is the first one.
    step: usize,
    /// Next item in the current step.
    item: usize,
    /// Work done so far and work in all, counted in multiplications.
    done: f64,
    all: f64,
    scores: Option<Vec<f32>>,
}

impl Pass {
    /// Share of the work that is done, from 0 to 1.
    pub fn progress(&self) -> f32 {
        (self.done / self.all) as f32
    }
}

impl Model {
    /// Reads and checks a model file. The error says what is wrong with it. The model keeps what it
    /// needs, so the file can be dropped afterwards.
    pub fn load(file: &[u8]) -> Result<Model, String> {
        Ok(Model { graph: graph::read(file)?, labels: graph::labels(file) })
    }

    /// The English names of the classes, in the order of the probabilities. Empty when the file
    /// has none.
    pub fn labels(&self) -> &[String] {
        &self.labels
    }

    /// Takes a photo: rows of pixels from the top, four bytes each (red, green, blue, opacity).
    /// Only the middle square is looked at.
    pub fn begin(&self, rgba: &[u8], w: u32, h: u32) -> Pass {
        let g = &self.graph;
        let photo = Photo::new(rgba, w, h, g.side);
        let mut tensors = vec![vec![]; g.sizes.len()];
        tensors[g.input] = vec![0; g.sizes[g.input] + SPARE];
        let steps = g.steps.iter().map(|s| (s.items, s.cost)).chain([(g.side, photo.cost())]);
        let all = steps.map(|(items, cost)| items as f64 * cost as f64).sum();
        Pass { photo, tensors, step: 0, item: 0, done: 0.0, all, scores: None }
    }

    /// Works on the photo until it is finished or `go_on` answers no. `go_on` is asked after each
    /// small piece of work. Returns the probability of each class when the photo is finished, and
    /// `None` when there is more to do.
    pub fn step(&self, pass: &mut Pass, go_on: &mut dyn FnMut() -> bool) -> Option<Vec<f32>> {
        while pass.scores.is_none() {
            self.piece(pass);
            if pass.scores.is_none() && !go_on() {
                return None;
            }
        }
        pass.scores.clone()
    }

    fn piece(&self, pass: &mut Pass) {
        let g = &self.graph;
        let step = pass.step.checked_sub(1).map(|n| &g.steps[n]);
        let (count, cost) = step.map_or_else(|| (g.side, pass.photo.cost()), |s| (s.items, s.cost));
        let items = pass.item..count.min(pass.item + (PIECE / cost).max(1));
        match step {
            None => {
                let row = g.side * 3;
                for y in items.clone() {
                    pass.photo.row(y, &g.levels, &mut pass.tensors[g.input][y * row..(y + 1) * row]);
                }
            }
            Some(step) => self.work(step, pass, items.clone()),
        }
        pass.done += items.len() as f64 * cost as f64;
        pass.item = items.end;
        if pass.item == count {
            (pass.step, pass.item) = (pass.step + 1, 0);
        }
    }

    /// Works out some items of one step.
    fn work(&self, step: &Step, pass: &mut Pass, items: Range<usize>) {
        let last = items.end == step.items;
        let mut output = std::mem::take(&mut pass.tensors[step.to]);
        output.resize(self.graph.sizes[step.to] + SPARE, 0);
        let [a, b] = step.from.map(|t| &pass.tensors[t][..]);
        match &step.work {
            Work::Map(table) => kernel::map(table, a, &mut output, items),
            Work::Conv(c) => kernel::conv(c, a, &mut output, items),
            Work::Depthwise(c) => kernel::depthwise(c, a, &mut output, items),
            Work::Dense(c) => kernel::dense(c, a, &mut output, items),
            Work::Add(t) => kernel::add(t, a, b, &mut output, items),
            Work::Pool(w) => kernel::pool(w, a, &mut output, items),
            Work::Softmax(scale) => pass.scores = Some(kernel::softmax(*scale, &a[..self.graph.classes])),
        }
        pass.tensors[step.to] = output;
        if last {
            step.drop.iter().for_each(|t| pass.tensors[*t] = vec![]);
        }
    }
}
