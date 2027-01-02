//! 絵の画素: 画素の形式、形式の間の変換、パレット、切り抜きと向きの変換。
//!
//! 画素の値は Windows の WIC (windowscodecs) と同じにする (docs/measured/windowscodecs.md)。OS もゲストも知らない純粋な計算で、
//! 絵は「行をバイト単位に詰めた画素の並び」として受け取り、返す。

#[cfg(flux)]
extern crate flux_core;

mod cmyk;
mod convert;
mod dither;
mod file;
mod format;
mod linear;
mod palette;
mod place;
mod scale;
mod tagged;
pub mod bmp_write;
pub mod gif_write;
pub mod jpeg_write;
mod lsb;
pub mod png_write;
pub mod xmp;

pub use self::convert::{Conversion, Refused};
pub use self::dither::{Converting, Dither, Errors, Order, Pattern, Run, clear_below};
pub use self::file::{Shown, Stage, gif_stage, 
    Answer, Block, Close, Container, Ending, Entry, Extras, Profiles, Fault, File, Found, GifPart, Label, Groups, Item, Kind, Meta, Miss, Name, Picture, Place, Reading, Reads, Rows, Scan, Shrink, Tally, Unread, Value, Needed, Partial, Consumed, Plan, Planned, Reached, Stream, png_stream, shrunk, cut_bmp, Thumb, thumbnail, Color, colors};
pub use self::format::{Depth, Format};
pub use self::palette::{Census, Palette, Predefined};
pub use self::place::{Columns, Rect, Size, Turn, copy_row, last_mask, paste_row};
pub use self::tagged::Tiff;
pub use self::scale::{Held, Interpolation, Part, ScaleRefused, Scaler};
