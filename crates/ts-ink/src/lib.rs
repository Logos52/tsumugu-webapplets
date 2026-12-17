//! Geometry for handwriting practice: stroke matching, scoring, brush outlines,
//! practice grids and printable worksheets. Nothing here draws to a screen; every
//! function returns points, lines, numbers or SVG text.
//!
//! Stroke data is [`ts_packs::StrokeData`]: a square of 1024 units with y pointing
//! up, where the top edge is y = 900 and the bottom edge is y = -124. These are
//! called glyph coordinates. [`path::View`] converts them to and from pixels.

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

/// A point as `[x, y]`.
pub type Pt = [f32; 2];

/// Width and height of the glyph square, in units.
pub const BOX: f32 = 1024.0;
/// The y coordinate of the top edge of the glyph square.
pub const TOP: f32 = 900.0;
/// The centre of the glyph square.
pub const CENTRE: Pt = [512.0, 388.0];
