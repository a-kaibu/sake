//! オブジェクトの種類から決まる答え: GetObjectType・UnrealizeObject と、消すときにすること (guest/stock.golden・
//! guest/gdirandom.golden)。
//!
//! DC (SaveDC で積んだ状態を含む) が選んでいるペン・ブラシ・ビットマップを消すと、TRUE を返して使えるまま残り、選んでいる DC が無くなった
//! ときに消える (Windows 実機 guest/gdirandom.golden)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_save::Save;
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use crate::cases::Gdi32Case;
use crate::dc::Hgdi;
use crate::metafile::Format;

/// ペンかフォントか色空間が消されたか。
///
/// DC に選んだまま DeleteObject したペンは、Windows では TRUE を返した後もペンのまま残り
/// (GetObjectType は 1)、もう一度の DeleteObject は FALSE (選ぶのをやめた後も同じ)。DeleteObject したフォントは選んで
/// いてもいなくても GetObjectType が 6 のまま残り、選べない (guest/fontselect.golden)。消した色空間も GetObjectType が 14 のまま残る
/// (guest/colorsp.golden)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Life {
    /// 使える。
    #[save(1)]
    Live,
    /// 消した。
    #[save(2)]
    Deleted,
}

/// オブジェクトの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// メモリ DC。
    MemoryDc,
    /// 画面かウィンドウの DC。
    ShownDc,
    /// ビットマップ。
    Bitmap,
    /// ブラシ。
    Brush,
    /// 論理パレット。
    Palette,
    /// ペン。
    Pen,
    /// 論理フォント。
    Font(Life),
    /// 論理的な色空間。
    ColorSpace(Life),
    /// 領域。
    Region,
    /// 開いているメタファイルの DC。
    MetaDc(Format),
    /// 閉じたメタファイル。
    Metafile(Format),
}

impl Kind {
    /// GetObjectType の番号。画面とウィンドウの DC (測っていない) は `None`。
    #[must_use]
    pub const fn object_type(self) -> Option<u32> {
        Some(match self {
            Self::Pen => OBJ_PEN,
            Self::Brush => 2,
            Self::MetaDc(Format::Windows) => 4,
            Self::Palette => 5,
            Self::Font(_) => 6,
            Self::Bitmap => 7,
            Self::Region => 8,
            Self::Metafile(Format::Windows) => 9,
            Self::MemoryDc => 10,
            Self::MetaDc(Format::Enhanced) => 12,
            Self::Metafile(Format::Enhanced) => 13,
            Self::ColorSpace(_) => 14,
            Self::ShownDc => return None,
        })
    }
}

/// OBJ_PEN。
const OBJ_PEN: u32 = 1;
/// OBJ_DC (CreateDCA の表示の装置の DC、guest/createdc.golden)。
const OBJ_DC: u32 = 3;

/// 消えて表に無いハンドルのうち、答えの違うもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gone {
    /// 消えたペン。ハンドルの表の同じ場所を次のオブジェクトが使うまで種類が残る (guest/stock.golden の type.deleted)。
    Pen,
    /// 消したメタファイルか、捨てた拡張メタファイルの DC (guest/gdimeta.golden の deadtype、guest/gdimetafile.golden の
    /// memory.type.after)。
    Metafile,
}

/// 処理の関数が借りる、オブジェクトの表。
pub trait Table {
    /// CreateDCA の表示の装置の DC (消した後も) か。
    fn display(&self, handle: Hgdi) -> bool;

    /// 表のオブジェクトの種類。
    fn kind(&self, handle: Hgdi) -> Option<Kind>;

    /// 消えて表に無いハンドルの種類。
    fn gone(&self, handle: Hgdi) -> Option<Gone>;
}

/// `GetObjectType`。NULL は 0 と ERROR_INVALID_HANDLE。
///
/// # Errors
///
/// NULL 以外の GDI のオブジェクトでない値と、画面とウィンドウの DC。
pub fn get_object_type(table: &mut dyn Table, (object,): (Hgdi,)) -> Result<Answer, Halt> {
    let invalid = Answer::fail(WinError::INVALID_HANDLE, 0);
    if table.display(object) {
        return Ok(Answer::new(OBJ_DC));
    }
    let kind = table.kind(object);
    if object.0 == 0 && kind.is_none() {
        return Ok(invalid);
    }
    match (table.gone(object), kind) {
        (Some(Gone::Pen), _) => Ok(Answer::new(OBJ_PEN)),
        (Some(Gone::Metafile), _) => Ok(invalid),
        (None, None) => Err(Halt::Refused(Gdi32Case::NotGdiObjectNotNull.into())),
        (None, Some(kind)) => kind.object_type().map(Answer::new).ok_or(Halt::Refused(Gdi32Case::ScreenAndWindowDc.into())),
    }
}

/// `UnrealizeObject`。ブラシ (標準のものも) は TRUE、NULL とペンは FALSE。どれも最後のエラーは変えない (guest/dcstate.golden)。
///
/// # Errors
///
/// NULL でもブラシでもペンでもないハンドル。
pub fn unrealize_object(table: &mut dyn Table, (object,): (Hgdi,)) -> Result<Answer, Halt> {
    if object.0 == 0 {
        return Ok(Answer::new(FALSE));
    }
    match table.kind(object) {
        Some(Kind::Brush) => Ok(Answer::new(TRUE)),
        Some(Kind::Pen) => Ok(Answer::new(FALSE)),
        _ => Err(Halt::Refused(Gdi32Case::NotBrushOrPen.into())),
    }
}

/// オブジェクトを消すときにすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deletion {
    /// 標準のオブジェクトか、選んだまま消したフォント: そのままで TRUE。
    Untouched,
    /// 無いか、もう消したか、DC に選んだ色空間: 何もせずに FALSE。
    Missing,
    /// 消したものとしてハンドルを残して TRUE。
    Keep,
    /// 選んでいる DC が無くなるまで残して TRUE。
    Doom,
    /// 表から消して TRUE。
    Remove,
    /// 表から消して FALSE (閉じた WMF)。
    Destroy,
    /// Windows で測っていない。
    Refuse(Gdi32Case),
}

/// 消すオブジェクトの立場。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Standing {
    /// 標準のオブジェクトか。
    pub stock: bool,
    /// DC に選んであるか。
    pub in_use: bool,
}

/// 種類 `kind` のオブジェクトを消すときにすること。
///
/// # 契約
/// - 後: 標準なら `Untouched`、無いか消したもの・選んである色空間なら `Missing`、DC と選んであるパレットなら `Refuse`、フォント・色空間なら `Keep` (選んだまま消したフォントは `Untouched`)、選んであるペン・ブラシ・ビットマップなら `Doom`、他は `Remove` @kani(gdi_deletion) @test(sake::guests fontselect::the_default_host_matches_windows) @test(sake::guests colorsp::the_default_host_matches_windows) @test(sake::guests gdirandom::the_default_host_matches_windows)
#[must_use]
pub const fn deletion(kind: Option<Kind>, Standing { stock, in_use }: Standing) -> Deletion {
    if stock {
        return Deletion::Untouched;
    }
    let Some(kind) = kind else { return Deletion::Missing };
    match kind {
        Kind::Font(Life::Deleted) => if in_use { Deletion::Untouched } else { Deletion::Missing },
        Kind::ColorSpace(Life::Deleted) | Kind::MetaDc(_) | Kind::Metafile(Format::Enhanced) => Deletion::Missing,
        Kind::MemoryDc | Kind::ShownDc => Deletion::Refuse(Gdi32Case::DcHandle),
        Kind::Palette => if in_use { Deletion::Refuse(Gdi32Case::PaletteSelectedInDc) } else { Deletion::Remove },
        Kind::ColorSpace(Life::Live) => if in_use { Deletion::Missing } else { Deletion::Keep },
        // 消したフォントは、選んでいてもいなくても GetObjectType が OBJ_FONT のまま残る (guest/fontselect.golden の delete.*)。
        Kind::Font(Life::Live) => Deletion::Keep,
        Kind::Bitmap | Kind::Brush | Kind::Pen => if in_use { Deletion::Doom } else { Deletion::Remove },
        Kind::Region => Deletion::Remove,
        // DeleteObject はメタファイルの DC (上の消した色空間と同じ腕) と EMF には FALSE、WMF は消すが FALSE (guest/gdimeta.golden の delobj)。
        Kind::Metafile(Format::Windows) => Deletion::Destroy,
    }
}
