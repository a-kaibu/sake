//! 塗る色を画素に重ねる計算。

pub mod area;
pub mod brush;
pub mod cover;
pub mod cubic;
pub mod fraction;
mod inverse;
pub mod stretch;
pub mod lent;
pub mod mix;
pub mod part;
pub mod gouraud;
pub mod radial;
pub mod row;
pub mod recolor;
pub mod resampled;
pub mod sample;
pub mod slant;
pub mod shape;
pub mod sixteen;
pub mod trace;
pub mod turned;
pub mod unit;
pub mod wrap;

#[cfg(test)]
mod tests;
