//! `SelectObject` と `CreateCompatibleDC` (guest/fontselect.golden・guest/dibdevice.golden・guest/gdirandom.golden)。

#[cfg(test)]
mod tests;

use sake_core::end::Broken;
use sake_winapi::args::Hdc;
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};

use super::{Choice, Selecting, choice};
use crate::cases::Gdi32Case;
use crate::colorspace::calls::{Selection, Spaces, choose};
use crate::dc::Hgdi;
use crate::freeing::{self, Changed, Frees};

/// DC に選ぼうとするハンドルの指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offered {
    /// ビットマップ。`owner` は選んでいる DC。
    Bitmap {
        /// 選んでいる DC。
        owner: Option<Hgdi>,
    },
    /// ホストが絵を持つビットマップ (システムのカーソルの絵)。
    Artwork,
    /// ペンかブラシか、消していないフォント。
    Tool,
    /// 消したフォントか色空間。
    Deleted,
    /// 論理パレット。`stock` は標準のパレット。
    Palette {
        /// 標準のパレットか。
        stock: bool,
    },
    /// 消していない色空間。
    ColorSpace,
    /// DC・領域・メタファイルか、無いハンドル。
    Unselectable,
}

/// 処理の関数が借りる、オブジェクトの表。
pub trait Table: freeing::Table + Spaces {
    /// ハンドルの指すもの。
    fn offered(&self, object: Hgdi) -> Offered;

    /// フォントのハンドルか。
    fn is_font(&self, object: Hgdi) -> bool;

    /// 消したオブジェクトのハンドルか。
    fn is_deleted(&self, object: Hgdi) -> bool;

    /// DC なら、ビットマップを選んでいるか。
    fn holds_bitmap(&self, dc: Hgdi) -> Option<bool>;

    /// DC にペン・ブラシ・フォント・ビットマップを選び、前に選んでいたものを返す。選べなければ何も変えず `None`。
    fn pick(&mut self, dc: Hgdi, object: Hgdi) -> Option<Hgdi>;

    /// 既定のビットマップを選んだメモリ DC を作る。番号が尽きれば `None`。
    fn add_memory_dc(&mut self) -> Option<Hgdi>;
}

/// 扱わない理由で止まる。
fn refused(case: Gdi32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 表を変えずに値を返す。
const fn answered(value: u32) -> Changed {
    Changed::Answered(Answer::new(value))
}

/// 表を変えずに、最後のエラーを書いて NULL を返す。
const fn failed(error: WinError) -> Changed {
    Changed::Answered(Answer::fail(error, 0))
}

/// `SelectObject`。
///
/// ビットマップなら前のビットマップを放して新しいものを DC に選び、ブラシ・ペン・フォントなら替えて、前に選んでいたものの
/// ハンドルを返す。消したものと別の DC に選んであるビットマップは選ばずに NULL。フォントを NULL の DC に選べば
/// `ERROR_INVALID_HANDLE`、`DeleteDC` で消した DC なら `ERROR_INVALID_PARAMETER`、標準のパレットは `ERROR_INVALID_FUNCTION` で
/// NULL。NULL のオブジェクトは何も選ばず最後のエラーも変えずに NULL。外れて選ぶ DC の無くなった、消した DIB の画素の
/// メモリは返す。
pub struct SelectObject;

impl Frees for SelectObject {
    type Args = (Hdc, Hgdi);
    type Table = dyn Table;

    fn change(table: &mut Self::Table, (dc, object): Self::Args) -> Result<Changed, Halt> {
        let chosen = choice(Selecting { dc: dc.0, dead: table.is_dead_dc(Hgdi(dc.0)), object: object.0, font: table.is_font(object), gone: table.is_deleted(object) });
        match chosen {
            Choice::Fail(error) => return Ok(failed(error)),
            Choice::Gone => return Ok(answered(0)),
            Choice::Nothing | Choice::Select => {}
        }
        let dc = Hgdi(dc.0);
        if table.holds_bitmap(dc).is_none() {
            return Err(refused(Gdi32Case::NotDc));
        }
        if chosen == Choice::Nothing {
            return Ok(answered(0));
        }
        let unpicked = match table.offered(object) {
            // 標準のパレットは選べない (guest/fontselect.golden の memory.stock15)。
            Offered::Palette { stock: true } => return Ok(failed(WinError::INVALID_FUNCTION)),
            Offered::Palette { stock: false } => return Err(refused(Gdi32Case::SelectedPalette)),
            Offered::Artwork => return Err(refused(Gdi32Case::ArtworkPixels)),
            Offered::Bitmap { owner: Some(owner) } if owner != dc => return Ok(answered(0)),
            Offered::Bitmap { .. } => refused(Gdi32Case::BitmapIntoWindowDc),
            Offered::Tool => Halt::Broken(Broken::State("選んだ DC が無い")),
            // 消したフォントと色空間は選べない (guest/fontselect.golden と guest/colorsp.golden の deleted.select)。
            Offered::Deleted => return Ok(answered(0)),
            Offered::ColorSpace => return choose(table, Selection { dc, space: object }).map(Changed::Answered),
            Offered::Unselectable => return Err(refused(Gdi32Case::UnselectableHandle)),
        };
        let old = table.pick(dc, object).ok_or(unpicked)?;
        Ok(Changed::freed(old.0, table.orphans()))
    }
}

/// `CreateCompatibleDC`: NULL (画面)、画面かウィンドウの DC と互換の、既定のビットマップを選んだメモリ DC を作る。
/// 画面とウィンドウの DC は同じ 32 ビットの形式なので、どれからも同じ DC になる。
///
/// # Errors
///
/// DC でないハンドル、メモリ DC、オブジェクトの番号が尽きた。
pub fn create_compatible_dc(table: &mut dyn Table, (dc,): (Hdc,)) -> Result<Answer, Halt> {
    if dc.0 != 0 && table.holds_bitmap(Hgdi(dc.0)).ok_or_else(|| refused(Gdi32Case::NotDc))? {
        return Err(refused(Gdi32Case::CompatibleWithMemoryDc));
    }
    let made = table.add_memory_dc().ok_or(Halt::Exhausted(kome::Resource::Objects))?;
    Ok(Answer::new(made.0))
}
