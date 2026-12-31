//! ブラシの模様と、模様で面を塗ること。

mod colors;
mod fill;
mod inks;
mod inside;
mod pattern;
#[cfg(test)]
mod tests;
mod tile;
pub mod calls;
pub mod global;

pub use colors::{hatch_raw, solid_raw, transferred};
pub use fill::{fill, fill_shape, paint};
pub(crate) use fill::fill_region;
pub use inks::{Inks, tile_cells};
pub use inside::{Inside, LaidInside};
pub use pattern::{Laid, Pattern, pattern};
pub use tile::{BS_PATTERN, Cells, Painting, Tile, painted, white_of};

use sake_core::end::Broken;
use sake_winapi::step::Halt;

use crate::canvas::{Canvas, Target};
use crate::cases::Gdi32Case;
use crate::colorref::ColorRef;
use crate::surface::{Quad, Rgb};

/// 白黒の装置のビットマップの白。
pub const WHITE: Rgb = Rgb { red: 0xFF, green: 0xFF, blue: 0xFF };
/// 白黒の装置のビットマップの黒。
pub const BLACK: Rgb = Rgb { red: 0, green: 0, blue: 0 };
/// 白黒の装置のビットマップの色表。
pub const MONO_TABLE: [Quad; 2] = [Quad { blue: 0, green: 0, red: 0, reserved: 0 }, Quad { blue: 0xFF, green: 0xFF, red: 0xFF, reserved: 0 }];

/// 扱わない理由で止まる。
fn refused(case: Gdi32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 内部の不変条件の違反。
const fn broken(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

/// COLORREF の、描く先 `target` での色: DC の選ぶパレットと画素の色表で求める。
///
/// # Errors
///
/// 無いパレットと、[`ColorRef::color`] の拒む COLORREF。
pub fn ink(canvas: &dyn Canvas, target: &Target, color: ColorRef) -> Result<Rgb, Halt> {
    let entries = canvas.palette(target.dc.palette).ok_or(broken("DC の選んでいるパレットが無い"))?;
    color.color(entries, target.pixels.palette()).map_err(|outside| refused(Gdi32Case::from(outside)))
}
