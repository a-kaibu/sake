//! `GetObjectA`・`GetObjectW`: オブジェクトの種類の構造体を書く。
//!
//! 全て Windows 実機 (guest/stock.golden・guest/objectw.golden・guest/gdigone.golden) で測った。大きさの規則は種類ごとに違う:
//! ブラシは大きさの分まで (12 バイトまで) 書いて常に 12、ペンは 16 より小さければ何も書かずに 0、ビットマップは 24 より
//! 小さければ何も書かずに 0、フォントは 28 から 124 までの大きさをそのまま返す。

#[cfg(test)]
mod tests;
mod writing;

use sake_kernel32_core::codepage::CodePage;
use sake_winapi::args::{DataLength, Hdc};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::Gdi32Case;
use crate::colorspace::ColorSpace;
use crate::dc::Hgdi;
use crate::family::Family;
use crate::logfont::Font;
use crate::palette::calls::{OBJECT_LEN, palette_object};
use crate::tools::brush::Brush;
use crate::tools::pen::Pen;

/// BITMAP の大きさ。
pub const BITMAP_LEN: u32 = 24;
/// DIBSECTION の大きさ (BITMAP、BITMAPINFOHEADER、dsBitfields、dshSection、dsOffset)。
pub const DIBSECTION_LEN: u32 = 84;
/// LOGBRUSH の大きさ。
pub const LOGBRUSH_LEN: u32 = 12;
/// LOGPEN の大きさ。
pub const LOGPEN_LEN: u32 = 16;

/// GetObject が書くものの形 (オブジェクトから写した値)。
#[derive(Debug)]
pub enum Shape {
    /// 表に無い値。
    Missing,
    /// メタファイルかその DC (GetObject は測っていない)。
    Metafile,
    /// DC か領域。
    Handle,
    /// どの DC にも選んでいない消したフォント。
    GoneFont,
    /// ペン。
    Pen(Pen),
    /// フォント (選んだまま消したフォントも)。
    Font(Box<Font>),
    /// 論理パレットの項目。
    Palette(Vec<u32>),
    /// ブラシと、模様のブラシならその lbStyle。
    Brush(Brush, Option<u32>),
    /// 色空間。
    ColorSpace(ColorSpace),
    /// 既定のビットマップか装置のビットマップの BITMAP の 6 語。
    Device([u32; 6]),
    /// DIB の BITMAP の 6 語と、4・8 ビットでない DIB なら DIBSECTION の残りの 15 語。
    Dib([u32; 6], Option<[u32; 15]>),
}

/// GetObject の読むオブジェクトの表。
pub trait Objects {
    /// `handle` のオブジェクトの形。
    fn shape(&self, handle: Hgdi) -> Shape;

    /// 消したオブジェクトの種類。GDI が作ったことのない値は `None`。
    fn gone_family(&self, handle: Hgdi) -> Option<Family>;

    /// DeleteDC した DC か。
    fn deleted_dc(&self, handle: Hgdi) -> bool;

    /// 色空間のプロファイルの名前を初めて求めるなら真 (以後は偽)。
    fn first_profile_name(&mut self) -> bool;
}

/// 処理の関数の引数のほかに借りるもの。
pub struct Describing<'a> {
    /// オブジェクトの表。
    pub table: &'a mut dyn Objects,
    /// 出力先のゲストのメモリ。
    pub guest: Guest<'a>,
    /// 既定の ANSI コードページ。
    pub code_page: CodePage,
}

/// A と W。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// GetObjectA。
    Ansi,
    /// GetObjectW。
    Wide,
}

/// GetObject の引数: オブジェクト、出力先の大きさ、出力先。
type Arguments = (Hdc, DataLength, Va);

/// 扱わない理由で止まる。
fn refused(case: Gdi32Case) -> Halt {
    Halt::Refused(case.into())
}

/// `GetObjectA`。
///
/// # Errors
///
/// [`get_object`] の拒むもの。
pub fn get_object_a(lent: Describing<'_>, arguments: Arguments) -> Result<Answer, Halt> {
    get_object(lent, Form::Ansi, arguments)
}

/// `GetObjectW`。
///
/// # Errors
///
/// [`get_object`] の拒むもの。
pub fn get_object_w(lent: Describing<'_>, arguments: Arguments) -> Result<Answer, Halt> {
    get_object(lent, Form::Wide, arguments)
}

/// オブジェクトの種類の構造体を書く。領域と DC は ERROR_INVALID_HANDLE で 0。どの DC にも選んでいない消したフォントは、
/// 何も書かず、出力先が NULL なら LOGFONT の大きさ、他は 0 (guest/dialog.golden の font.after と guest/objectw.golden の
/// font.gone)。
///
/// 拒むもの: GDI が作ったことのある値でオブジェクトでないもの (消したものの答えのあるものを除く)、種類ごとの測っていない大きさ
/// (ブラシは 1 から 7、4・8 ビットの DIB の 84 以上、パレットは 124 より大きい、色空間は 0・124・A か W の大きさでない)、
/// 書けない出力先。
fn get_object(mut lent: Describing<'_>, form: Form, (object, size, out): Arguments) -> Result<Answer, Halt> {
    let (object, size) = (Hgdi(object.0), size.0);
    match lent.table.shape(object) {
        Shape::Missing => writing::gone(lent.table, object, size, out),
        Shape::Metafile => Err(refused(Gdi32Case::NotDcOrGdiObject)),
        Shape::Handle => Ok(Answer::fail(WinError::INVALID_HANDLE, 0)),
        Shape::GoneFont => Ok(Answer::new(if out.get() == 0 { writing::logfont_len(form) } else { 0 })),
        Shape::Pen(pen) => writing::pen(&mut lent.guest, pen, size, out),
        Shape::Font(font) => writing::font(&mut lent, form, &font, size, out),
        Shape::Palette(entries) => palette_object(lent.guest, &entries, size, out),
        Shape::Brush(brush, tile_style) => writing::brush(&mut lent.guest, (brush, tile_style), size, out),
        Shape::ColorSpace(space) => writing::color_space(&mut lent, form, &space, size, out),
        Shape::Device(words) => writing::bitmap(&mut lent.guest, (&words, None), size, out),
        // 4・8 ビットの DIB は DIBSECTION の残り (色の数) を測っていない。
        Shape::Dib(_, None) if size >= DIBSECTION_LEN && out.get() != 0 => Err(refused(Gdi32Case::DibOtherObjectSize)),
        Shape::Dib(words, rest) => writing::bitmap(&mut lent.guest, (&words, rest), size, out),
    }
}
