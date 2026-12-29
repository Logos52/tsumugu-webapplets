pub mod brush;
pub mod geom;
pub mod grid;
pub mod homography;
pub mod matcher;
pub mod path;
pub mod place;
pub mod predict;
pub mod raster;
pub mod sheet;
pub mod soak;

pub type Pt = [f32; 2];

pub const BOX: f32 = 1024.0;

pub const TOP: f32 = 900.0;

pub const CENTRE: Pt = [512.0, 388.0];
