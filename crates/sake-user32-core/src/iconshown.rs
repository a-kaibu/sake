//! ハンドルが指すアイコンを、画面と同じ 32 ビットの画素で見せる (GdipCreateBitmapFromHICON)。
//!
//! Windows 実機 (guest/gdiphic.golden): 色の面を持つアイコンは、AND の面が 0 の画素が色に不透明の印を足したもの、
//! 1 の画素が全て 0 になる (色の面の上の 8 ビットは捨てる)。カーソルと白黒のアイコンは絵にならない。

use crate::cases::User32Case;
use crate::cursors::{ARROW, Cursor, Hcursor, Picture, Xor};
use crate::icon::{expanded, plane_bit, plane_len};
use crate::iconinfo::Reading;
use crate::iconres::{Made, Plane};

#[cfg(test)]
mod tests;

/// ハンドルの指すもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shown {
    /// 色の面を持つアイコン: 幅・高さと、上の行から順の画素 (上の 8 ビットの下に赤・緑・青)。
    Colored {
        /// 大きさ。
        size: sake_geom::Size<u32>,
        /// 画素。
        argb: Vec<u32>,
    },
    /// カーソルか白黒のアイコン。
    Plain,
    /// 無いハンドル。
    Nothing,
}

/// AND の面と色の面を重ねた画素。
fn colored(icon: &Cursor, texels: &[u32]) -> Shown {
    let size = sake_geom::Size { width: icon.size.0, height: icon.size.1 };
    let mut argb = Vec::new();
    for (mask, texel) in expanded(&icon.and, size).iter().zip(texels) {
        argb.push(if mask.red == 0 { *texel | 0xff00_0000 } else { 0 });
    }
    Shown::Colored { size, argb }
}

/// アイコンの像 `picture` の指すもの。
fn pictured(picture: &Picture) -> Result<Shown, User32Case> {
    if let Picture::Indirect(icon) = picture {
        if let Xor::Color(texels) = &icon.xor {
            return Ok(colored(icon, texels));
        }
        if let Xor::Solid(texels) = &icon.xor {
            return Ok(colored(icon, texels));
        }
        return Ok(Shown::Plain);
    }
    if let Picture::Mono(_) = picture {
        return Ok(Shown::Plain);
    }
    Err(User32Case::SystemCursorPlanes)
}

/// 画素 `pargb` (上の行から順の、不透明度を掛けた 32 ビット) のアイコンの像 (GdipCreateHICONFromBitmap、guest/gdiphbi.golden)。
/// 熱点は幅と高さの半分で、不透明度が 255 でない画素は AND の面が 1 になる。
///
/// # 契約
/// - 後: 色の面は渡した画素 @proptest(tests::an_icon_made_from_pixels_shows_the_opaque_ones)
#[must_use]
pub fn made_of(size: sake_geom::Size<u32>, pargb: Vec<u32>) -> Made {
    let mut and = vec![0u8; plane_len(size)];
    let mut texels = pargb.iter();
    for y in 0..size.height {
        for x in 0..size.width {
            let (at, shift) = plane_bit(size.width, sake_geom::Point { x, y });
            let clear = texels.next().is_some_and(|texel| texel.to_be_bytes()[0] != 0xff);
            if let (true, Some(byte), Some(bit)) = (clear, and.get_mut(sake_num::host_len(at)), 1u8.checked_shl(shift)) {
                *byte |= bit;
            }
        }
    }
    let hot = ((size.width / 2).cast_signed(), (size.height / 2).cast_signed());
    Made { hot, size: (size.width, size.height), and, xor: Plane::Alpha(pargb) }
}

/// ハンドル `handle` の指すもの。
///
/// # Errors
/// 画素を持たないアイコン。
///
/// # 契約
/// - 拒む: 始めの今のカーソル、像を読んでいないアイコン、システムと題名の欄のアイコン、消える印のついたカーソルは、その違い @test(tests::only_icons_with_colors_have_pixels)
/// - 後: 色の面を持つアイコンは画素、カーソルと白黒のアイコンは `Plain`、無いハンドルは `Nothing` @proptest(tests::masked_pixels_are_clear_and_the_rest_are_opaque)
pub fn shown(view: &Reading<'_>, handle: Hcursor) -> Result<Shown, User32Case> {
    if view.cursors.doomed.contains(&handle) {
        return Err(User32Case::UncreatedOrDyingCursor);
    }
    if view.cursors.drawn(handle).is_some() || handle == view.arrow || view.shared.cursors.contains(handle) {
        return Ok(Shown::Plain);
    }
    if let Some(picture) = view.cursors.picture(handle) {
        return pictured(picture);
    }
    let unread = handle == ARROW || view.shared.icons.contains(handle) || view.cursors.undrawn(handle) || view.made.is_made(handle.0);
    if unread { Err(User32Case::SystemCursorPlanes) } else { Ok(Shown::Nothing) }
}
