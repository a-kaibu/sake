//! 絵のファイルの中の絵 (IWICBitmapFrameDecode) の画素を、流れを読みながら作る。
//! 流れを動かして読むこと、最後のエラー、置き場の数は実行に触れるので、[`Frames`] に頼む。
//!
//! 全て Windows 実機 (guest/wicframe.golden・guest/wicrooms.golden・guest/wicdecoder.golden・guest/wicpng.golden・guest/wicjpeg.golden) で測った。
//! - 画素は写すたびに読む。BMP は写す行だけ、PNG は初めと上の行へ戻るときに画素の全て、GIF と JPEG は上の行へ戻るときに初めから読み直し、
//!   流れの位置と最後のエラーに見える ([`caught_up`])。
//! - 縦に粗い部品を持つ JPEG は、行を飛ばして写すと前の行が見えることがある ([`crate::decoder::state::Progress::seen`]、guest/wicskip.golden)。
//! - 読み直す所の流れの中身が、作ったときと違えば止まる。
//! - 4096 バイトを超える GIF と JPEG の途中までの写しは、どこまで読んだかを測っていないので、流れの位置を読み手だけが知る所にする。

use std::rc::Rc;

use sake_image::{Picture, Rect, Shrink};
use sake_num::{Absent, OrAbsent as _};
use sake_ole32_core::flow::Spot;

use crate::cases::WindowscodecsCase;
use crate::decoder::state::{Decoding, Tap};
use crate::grid::{column, lines};
use crate::object::Object;
use crate::refusal::{Refusal, faulted};
use crate::source::pixels::row_len;
use crate::source::rows::Rows;
use crate::source::{Objects, framed, picture};

mod reading;
mod scanning;
#[cfg(test)]
mod tests;

pub use reading::{again, caught_up};
pub use scanning::scanned;

/// 絵の画素を作れない訳。
#[derive(Debug, PartialEq, Eq)]
pub enum Stopped<E> {
    /// 測っていない使い方。
    Case(WindowscodecsCase),
    /// 失敗の HRESULT。
    Refused(Refusal),
    /// 物の状態が手順と合わない。
    Broken(&'static str),
    /// [`Frames`] の失敗。
    Host(E),
}

impl<E> From<Refusal> for Stopped<E> {
    fn from(refusal: Refusal) -> Self {
        Self::Refused(refusal)
    }
}

impl<E> From<WindowscodecsCase> for Stopped<E> {
    fn from(case: WindowscodecsCase) -> Self {
        Self::Case(case)
    }
}

/// 絵を読む物の、実行に触れるところ。
pub trait Frames {
    /// 読む失敗。
    type Error;

    /// 物の表。
    fn objects(&mut self) -> &mut Objects;

    /// 流れ `tap` の位置。
    ///
    /// # Errors
    ///
    /// 読めない流れ。
    fn spot(&mut self, tap: Tap) -> Result<Spot<u64>, Self::Error>;

    /// 流れ `tap` の位置を `at` にする。
    ///
    /// # Errors
    ///
    /// 動かせない流れ。
    fn place(&mut self, tap: Tap, at: u64) -> Result<(), Self::Error>;

    /// 流れ `tap` の位置から `count` バイトまで読む。
    ///
    /// # Errors
    ///
    /// 読めない流れ。
    fn pull(&mut self, tap: Tap, count: u32) -> Result<Vec<u8>, Self::Error>;

    /// 流れ `tap` の位置を、番号 `reader` の読み手だけが知る所にする。
    ///
    /// # Errors
    ///
    /// 読めない流れ。
    fn cast_off(&mut self, tap: Tap, reader: u32) -> Result<(), Self::Error>;

    /// 流れ `tap` を読むと最後のエラーが変わりうるか。
    ///
    /// # Errors
    ///
    /// 読めない流れ。
    fn resets_error(&mut self, tap: Tap) -> Result<bool, Self::Error>;

    /// ゲストの最後のエラー。
    ///
    /// # Errors
    ///
    /// 読めない。
    fn last_error(&mut self) -> Result<u32, Self::Error>;

    /// PNG の画素を広げる置き場を取る。ヒープが伸びるなら最後のエラーは 0 になる。
    ///
    /// # Errors
    ///
    /// 最後のエラーを書けない。
    fn take_room(&mut self) -> Result<(), Self::Error>;
}

/// 進む先。
type Stepped<H, T> = Result<T, Stopped<<H as Frames>::Error>>;

/// `this` の絵のデコーダーと番目。
fn shown<H: Frames>(host: &mut H, this: u32) -> Stepped<H, (&Decoding, u32)> {
    framed(host.objects(), this).map_err(|_| Stopped::Case(WindowscodecsCase::NotWicObject))
}

/// `this` のデコーダーの状態。`this` はデコーダーか、その絵のポインタ。
fn held<H: Frames>(host: &mut H, this: u32) -> Stepped<H, &mut Decoding> {
    match host.objects().kind_mut(this) {
        Some(Object::Decoder(decoding)) => Ok(decoding),
        _ => Err(Stopped::Case(WindowscodecsCase::NotWicObject)),
    }
}

/// `this` の絵。
fn shot<H: Frames>(host: &mut H, this: u32) -> Stepped<H, &Picture> {
    let (decoding, number) = shown(host, this)?;
    picture(decoding, number).ok_or(Stopped::Broken("デコーダーの絵"))
}

/// `shrink` に縮めた JPEG の絵。初めて使う割合なら読んで覚える。
fn shrunk<H: Frames>(host: &mut H, this: u32, shrink: Shrink) -> Stepped<H, Rc<Picture>> {
    let decoding = shown(host, this)?.0;
    if let Some((_, shot)) = decoding.shrunk.iter().find(|(at, _)| *at == shrink) {
        return Ok(Rc::clone(shot));
    }
    let shot = Rc::new(sake_image::shrunk(&decoding.data, shrink).map_err(|_| Stopped::Broken("一度読めた JPEG"))?);
    held(host, this)?.shrunk.push((shrink, Rc::clone(&shot)));
    Ok(shot)
}

/// 絵の矩形の画素。行は `seen` の番目。
///
/// # Errors
///
/// 画素の壊れたファイルは [`faulted`]。
///
/// # 契約
/// - 前: `rect` は絵に収まる空でない矩形 @caller
/// - 後: 詰めた行の画素 @test(sake::guests wicframe::the_default_host_matches_windows) @test(sake::guests wicpng::the_default_host_matches_windows) @test(sake_windowscodecs_core::frame::tests::a_drawn_band_has_one_row_per_line)
pub fn drawn<E>(shot: &Picture, rect: Rect, seen: &[u32]) -> Result<Rows, Stopped<E>> {
    let format = shot.format;
    let held = shot.pixels.as_ref().map_err(|fault| faulted(*fault))?;
    let row = row_len(format, rect.size.width)?;
    let mut bytes = Vec::new();
    for &y in seen {
        let start = bytes.len();
        bytes.extend(std::iter::repeat_n(0, row));
        bytes.get_mut(start..).and_then(|target| sake_image::copy_row(format, held.row(y), sake_image::Columns { x: rect.x, width: rect.size.width }, target)).ok_or(Stopped::Broken("絵の行"))?;
    }
    Ok(Rows { bytes, whole: column(format, rect.x).aligned })
}

/// 絵の矩形の画素を読む。流れの位置と最後のエラーは Windows の読み手と同じに変わる。
///
/// # Errors
///
/// 画素の壊れたファイル、流れの中身の変化、ゲームの流れのデコーダー。
///
/// # 契約
/// - 前: `rect` は `shrink` に縮めた絵に収まる空でない矩形。縮めるのは JPEG だけ @caller
/// - 後: 詰めた行の画素 @test(sake::guests wicframe::the_default_host_matches_windows) @test(sake::guests wicpng::the_default_host_matches_windows) @test(sake::guests wicshrink::the_default_host_matches_windows) @test(sake_windowscodecs_core::frame::tests::a_game_stream_is_not_copied)
/// - 失敗: 変えうる host — 流れを読んだ後で断る
pub fn rows<H: Frames>(host: &mut H, this: u32, rect: Rect, shrink: Shrink) -> Result<Rows, Stopped<H::Error>> {
    // ゲームの流れのデコーダーは見出ししか持たないので、画素は写さない。
    if matches!(shown(host, this)?.0.tap, Tap::Guest(_)) {
        return Err(WindowscodecsCase::ForeignStream.into());
    }
    let small = if shrink == Shrink::Whole { None } else { Some(shrunk(host, this, shrink)?) };
    let whole = shot(host, this)?;
    let picture = small.as_deref().absent(Absent::Omitted, whole);
    let (reads, below) = (picture.reads, lines(rect).end == picture.size.height);
    let seen = caught_up(host, this, (rect, shrink), (reads, below))?;
    match &small {
        Some(small) => drawn(small, rect, &seen),
        None => drawn(shot(host, this)?, rect, &seen),
    }
}
