//! GDI+ の絵の画素: 色の並び、色の並びの間の変換、パレット。

pub mod area;
pub mod convert;
pub mod bmp;
pub mod dib;
pub mod format;
pub mod gdi;
pub mod jpeg;
pub mod over;
pub mod palette;
pub mod plane;
pub mod png;
pub mod rotate;
pub mod spot;

#[cfg(test)]
mod tests;
