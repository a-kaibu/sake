//! OLE の絵: `OleLoadPicture` (ole32 の流れの JPEG と BMP を読んだ IPicture) と、絵の方法。
//!
//! 全て Windows 実機 (guest/olepicture.golden・guest/olebmp.golden) で測った。
//! - OleLoadPicture(流れ, 大きさ, 実行の形, IID_IPicture, &絵): 流れの位置から終わりまでを JPEG ([`jpeg`]) か BMP ([`bmp`]) として読み、S_OK で最後の
//!   エラーを 0 にする。流れの位置は終わりへ進む (guest/olepicpos.golden)。流れの参照は増やさない (後の Release が 0 を返す)。絵は下から上の DIB の
//!   ビットマップ (JPEG は灰色も 24 ビットで B=G=R、BMP は元のビットの数) で、HIMETRIC の大きさは画素の数を 96 DPI で換算して丸めた値
//!   (MulDiv(画素, 2540, 96))。
//! - IPicture の get_Type は PICTYPE_BITMAP (1)、get_Width・get_Height は HIMETRIC の大きさ、get_Handle は
//!   ビットマップのハンドル。
//! - Render は、絵と同じ画素の大きさで上下を返さない二つの形 (転送先の上下を返して転送元をそのまま、または
//!   転送先をそのままで転送元の上下を返す) を測り、どちらも絵をそのまま写して S_OK、最後のエラーは変えない。
//! - 絵の Release は参照が 0 になるとビットマップを消し (後の GetObjectA は 0)、最後のエラーは変えない。get_* も最後の
//!   エラーを変えない。
//! - ゲストが先にビットマップを DeleteObject で消していても、絵の Release は 0 を返し、最後のエラーは変えない。
//! - BMP は、大きさに 0 を渡しても流れの大きさを渡しても、実行の形が FALSE でも TRUE でも同じ絵になる。

use core::num::NonZeroU32;

use sake_gdi32_core::dc::Hgdi;
use sake_gdi32_core::surface::Layout;
use sake_geom::{Point, Size};
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::guest::Guest;
use sake_winapi::word::Word;

use crate::cases::Oleaut32Case;
use crate::pixels::BottomUp;

mod bmp;
pub mod calls;
mod jpeg;
#[cfg(test)]
mod tests;

/// HIMETRIC の 1 インチ (0.01 mm の数)。
const HIMETRIC_INCH: i32 = 2540;
/// 画面の DPI (GetDeviceCaps の LOGPIXELSX・LOGPIXELSY)。
const SCREEN_DPI: i32 = 96;

/// 読んだ絵。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Picture {
    /// DIB のビットマップ。
    bitmap: Hgdi,
    /// 画素の幅と高さ。
    pixels: (u32, u32),
    /// HIMETRIC の幅と高さ。
    himetric: (i32, i32),
}

/// 生きている絵の参照の数と中身 (COM の区画の番地から)。
#[derive(Debug, Default, Save)]
pub struct Pictures {
    held: BTreeMap<u32, (NonZeroU32, Picture)>,
}

impl Pictures {
    /// `this` の絵。
    ///
    /// # 契約
    /// - 拒む: 絵でないポインタは `NotPicture`
    /// - 後: その絵 @test(a_picture_lives_until_its_release)
    ///
    /// # Errors
    ///
    /// 上の拒むもの。
    pub fn picture(&self, this: u32) -> Result<Picture, Oleaut32Case> {
        self.held.get(&this).map(|(_, picture)| *picture).ok_or(Oleaut32Case::NotPicture)
    }

    /// 区画 `this` に作った絵を、参照 1 で覚える。
    fn insert(&mut self, this: u32, picture: Picture) {
        self.held.insert(this, (NonZeroU32::MIN, picture));
    }

    /// 参照を一つ減らした残り。最後の参照なら忘れて、その絵のビットマップを返す。
    fn release(&mut self, this: u32) -> Result<Result<NonZeroU32, Hgdi>, Oleaut32Case> {
        let (refs, picture) = self.held.get_mut(&this).ok_or(Oleaut32Case::NotPicture)?;
        let bitmap = picture.bitmap;
        Ok(if let Some(left) = refs.get().checked_sub(1).and_then(NonZeroU32::new) {
            *refs = left;
            Ok(left)
        } else {
            self.held.remove(&this);
            Err(bitmap)
        })
    }
}

/// 絵の方法が借りるもの。
pub struct Gallery<'a> {
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
    /// 生きている絵。
    pub pictures: &'a mut Pictures,
    /// プログラムの番地の幅。
    pub word: Word,
}

/// 絵の画素 (下から上の DIB)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dib {
    /// 大きさと行の並び。
    pub layout: Layout,
    /// 並びの通りの画素。
    pub pixels: Vec<u8>,
}

/// 画素の数を HIMETRIC にする。
///
/// # 契約
/// - 拒む: 大きすぎる数は `PictureTooLarge`
/// - 後: MulDiv(画素, 2540, 96) (0 から遠い側へ丸める) @test(himetric_rounds_like_mul_div)
fn himetric(pixels: u32) -> Result<i32, Oleaut32Case> {
    let pixels = i32::try_from(pixels).map_err(|_| Oleaut32Case::PictureTooLarge)?;
    let value = sake_num::mul_div(pixels, sake_num::Ratio { num: HIMETRIC_INCH, den: SCREEN_DPI });
    if value < 0 {
        return Err(Oleaut32Case::PictureTooLarge);
    }
    Ok(value)
}

/// 上から下へ `row` バイトずつ並ぶ画素 `rows` を、下から上の並び `layout` にする (行の終わりは 0 で埋める)。
///
/// # 契約
/// - 拒む: `row` が行の幅に収まらないか、行の数が高さと違えば `None`
/// - 後: 下の行から、`layout` の行の幅ずつ @test(sake::guests olepicture::the_default_host_matches_windows)
fn bottom_up(layout: Layout, row: usize, rows: &[u8]) -> Option<Vec<u8>> {
    let shape = BottomUp { height: sake_num::host_len(layout.height()), stride: sake_num::host_len(layout.stride()), row, bytes: sake_num::host_len(layout.bytes()) };
    shape.arranged(rows)
}

/// 絵の画素と HIMETRIC の大きさ (`Render` の形を見るもの)。
impl Picture {
    const fn sizes(self) -> (Size<u32>, Size<i32>) {
        (Size { width: self.pixels.0, height: self.pixels.1 }, Size { width: self.himetric.0, height: self.himetric.1 })
    }
}

/// 絵のビットマップを写す先の左上。
const fn at((x, y): (i32, i32)) -> Point<i32> {
    Point { x, y }
}
