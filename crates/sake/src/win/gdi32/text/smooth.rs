//! 字の平滑化の形と、DC に選んだフォントがどの形で使われているか。
//!
//! 字の幅の関数の答える前後の隙間は、字をどう描くかで変わる。描く形はフォントの品質と、DC の選んでいる面の画素の深さで決まるが、
//! ClearType の品質のフォントは、16 ビット以上の面を選んでいる間に一度使うと、浅い面へ替えても、他のフォントを選ぶまで ClearType のまま残る
//! (CI の Windows で測った。guest/textink.golden と guest/textkeep.golden)。機械のフォントの仮名や漢字を描くか寸法を読むだけの使い方は、
//! 残すときと残さないときがある ([`Trace::Unsettled`]。guest/textfade.golden)。

use sake_save::Save;
use super::font::Font;
use super::system::CLEARTYPE_QUALITIES;
use super::sysfont_of;
use crate::win::division::{ceil_div, floor_div};
use crate::win::gdi32::surface::Depth;
use crate::win::gdi32::{Bitmap, DcState, Format, Gdi, Hgdi, Life, Object, Surface};

/// lfQuality の ANTIALIASED_QUALITY。
const ANTIALIASED: u8 = 4;
/// lfQuality の NONANTIALIASED_QUALITY。
const NONANTIALIASED: u8 = 3;

/// 字の画素の作り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Smooth {
    /// 白黒。
    Bilevel,
    /// 灰色 (画素の横と縦を 4 つに分けて数える)。
    Gray,
    /// ClearType (画素の横を 6 つに分けて数える)。
    Clear,
}

/// 字の作り方が決まらない訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Unsmooth {
    /// DC でないか、生きたフォントでないか、測っていない品質。
    Unmeasured,
    /// ClearType の品質の浅い面で、跡が [`Trace::Unsettled`]。
    Unsettled,
}

/// 選んだフォントを ClearType で使った跡。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::win) enum Trace {
    /// 使っていない。
    #[save(1)]
    Fresh,
    /// 使った。浅い面でも ClearType のまま。
    #[save(2)]
    Kept,
    /// 使ったが、浅い面で ClearType のままかは、文字の並びと、他のフォントの前の使い方で変わる (docs/measured/gdi32.md)。
    #[save(3)]
    Unsettled,
}

/// 文字列を描くか寸法を読む使い方が、機械のフォントに残す跡。
///
/// # 契約
/// - 後: 全ての文字が U+2026 までなら [`Trace::Kept`]、仮名や漢字があれば [`Trace::Unsettled`] @kani(gdi_text_trace) @test(sake::gdi gdi::machine_font_traces_match_windows_until_kana_is_drawn)
///
/// 篩型で絞らない: 文字はどの値でも (比べるだけ)
pub(super) fn text_trace(units: &[u16]) -> Trace {
    if units.iter().all(|unit| *unit <= 0x2026) { Trace::Kept } else { Trace::Unsettled }
}

/// A の関数のバイトの [`text_trace`]。
///
/// # 契約
/// - 後: ASCII だけなら [`Trace::Kept`]、他は字がコードページで変わるので [`Trace::Unsettled`] @test(sake::guests textkeep::the_default_host_matches_windows)
///
/// 篩型で絞らない: バイトはどの値でも (比べるだけ)
pub(super) const fn bytes_trace(bytes: &[u8]) -> Trace {
    if bytes.is_ascii() { Trace::Kept } else { Trace::Unsettled }
}

impl Smooth {
    /// 品質 `quality` のフォントを、色の深い面 (`deep`) か、使った跡 `trace` のある後に使うときの形。
    ///
    /// # 契約
    /// - 拒む: 測っていない品質なら [`Unsmooth::Unmeasured`]、ClearType の品質の浅い面で跡が [`Trace::Unsettled`] なら [`Unsmooth::Unsettled`]
    /// - 後: NONANTIALIASED はいつも白黒、ANTIALIASED は深い面だけ灰色、ClearType の品質は深い面か使った後なら ClearType、他は白黒 @kani(gdi_smooth_forms) @test(sake::guests textkeep::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 品質はどの値でも (場合を分けるだけ)
    #[flux_rs::spec(fn(u8, bool, Trace) -> Result<Smooth, Unsmooth>)]
    fn of(quality: u8, deep: bool, trace: Trace) -> Result<Smooth, Unsmooth> {
        if quality == NONANTIALIASED || quality == ANTIALIASED && !deep {
            Ok(Smooth::Bilevel)
        } else if quality == ANTIALIASED {
            Ok(Smooth::Gray)
        } else if CLEARTYPE_QUALITIES.contains(&quality) {
            match (deep, trace) {
                (true, _) | (false, Trace::Kept) => Ok(Smooth::Clear),
                (false, Trace::Fresh) => Ok(Smooth::Bilevel),
                (false, Trace::Unsettled) => Err(Unsmooth::Unsettled),
            }
        } else {
            Err(Unsmooth::Unmeasured)
        }
    }

    /// 1/64 画素の左端 `least` から右端 `most` までの輪郭の灯す、画素の列の範囲 (右端は次の列)。
    ///
    /// # 契約
    /// - 拒む: 溢れれば `None`
    /// - 後: 白黒は画素の真ん中、灰色は画素の 4 つに分けた真ん中、ClearType は 6 つに分けた真ん中が、両端を含めて輪郭の中に入る画素の範囲 @kani(gdi_glyph_edges) @test(sake::guests textink::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (溢れは断る)
    #[flux_rs::spec(fn(Self, i64, i64) -> Option<(i64, i64)>)]
    pub(super) fn columns(self, least: i64, most: i64) -> Option<(i64, i64)> {
        let parts: i64 = match self {
            Smooth::Bilevel => 1,
            Smooth::Gray => 4,
            Smooth::Clear => 6,
        };
        // 標本 k の真ん中は (2k + 1) / (2 parts) 画素で、128 parts を掛けて比べる。
        let scaled = |at: i64| at.checked_mul(parts)?.checked_mul(2);
        let first = ceil_div(scaled(least)?.checked_sub(64)?, 128);
        let last = floor_div(scaled(most)?.checked_sub(64)?, 128);
        Some((floor_div(first, parts), floor_div(last, parts).checked_add(1)?))
    }
}

/// DC に選んだフォントと、選んでから ClearType で使ったか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct ChosenFont {
    /// 選んでいるフォント。
    #[save(1)]
    handle: Hgdi,
    /// ClearType で使った跡。
    #[save(2)]
    trace: Trace,
}

impl ChosenFont {
    /// 選んだばかりのフォント。
    ///
    /// # 契約
    /// - 後: まだ使っていない `handle` @test(sake::guests textkeep::the_default_host_matches_windows)
    #[must_use]
    pub const fn new(handle: Hgdi) -> ChosenFont {
        ChosenFont { handle, trace: Trace::Fresh }
    }

    /// 選んでいるフォントのハンドル。
    ///
    /// # 契約
    /// - 後: 最後に選んだハンドル @test(sake::guests fontselect::the_default_host_matches_windows)
    #[must_use]
    pub const fn handle(self) -> Hgdi {
        self.handle
    }

    /// 次に `handle` を選んだフォント。
    ///
    /// # 契約
    /// - 後: 同じハンドルなら使った形は残り、違えばまだ使っていないフォント @test(sake::guests textkeep::the_default_host_matches_windows)
    #[must_use]
    pub fn chosen(self, handle: Hgdi) -> ChosenFont {
        if self.handle == handle { self } else { ChosenFont::new(handle) }
    }
}

impl Gdi {
    /// DC の状態 `state` の選んだ生きたフォント。
    ///
    /// # 契約
    /// - 拒む: 消したフォントなら `None`
    /// - 後: 論理フォント @test(sake::guests textkeep::the_default_host_matches_windows)
    fn live_font(&self, state: &DcState) -> Option<&Font> {
        if let Object::Font(logical, Life::Live) = self.get(state.font.handle())? { Some(logical) } else { None }
    }

    /// DC の状態 `state` の面が、1 画素 16 ビット以上か。
    ///
    /// # 契約
    /// - 後: 画面とウィンドウと、画面と同じ装置のビットマップと、読み込んだ絵のビットマップと、16 ビット以上の DIB なら真 @test(sake::guests textkeep::the_default_host_matches_windows) @test(sake::guests textink::the_default_host_matches_windows)
    fn is_deep(&self, state: &DcState) -> bool {
        match state.surface {
            Surface::Window(_) | Surface::Screen => true,
            Surface::Bitmap(bitmap) => match self.bitmap(bitmap) {
                Some(Bitmap::Dib(dib)) => matches!(dib.layout.depth(), Depth::Rgb555 | Depth::Rgb565 | Depth::Rgb24 | Depth::Rgb32),
                Some(Bitmap::Device(device)) => matches!(device.format, Format::Screen),
                Some(Bitmap::Artwork(_)) => true,
                Some(Bitmap::Default) | None => false,
            },
        }
    }

    /// DC `dc` に選んだフォントの、今の字の作り方。
    ///
    /// # 契約
    /// - 拒む: DC でないか生きたフォントでなければ [`Unsmooth::Unmeasured`]、[`Smooth::of`] の拒むもの
    /// - 後: 品質と面の深さと、選んでから ClearType で使ったかで決まる [`Smooth::of`] @test(sake::guests textkeep::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u32) -> Result<Smooth, Unsmooth>)]
    pub(in crate::win) fn smooth_of(&self, dc: u32) -> Result<Smooth, Unsmooth> {
        let state = self.dc_ref(Hgdi(dc)).ok_or(Unsmooth::Unmeasured)?;
        let logical = self.live_font(state).ok_or(Unsmooth::Unmeasured)?;
        Smooth::of(logical.quality(), self.is_deep(state), state.font.trace)
    }

    /// DC `dc` のフォントを、字の形を決める関数で使った。
    ///
    /// # 契約
    /// - 後: ClearType で使えば、他のフォントを選ぶまで ClearType のまま。他は何もしない @test(sake::guests textkeep::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, u32))]
    pub(in crate::win) fn font_used(&mut self, dc: u32) {
        self.leave(dc, Trace::Kept);
    }

    /// DC `dc` のフォントで、機械のフォントなら跡 `trace` を残す文字列を描いたか、その寸法を読んだ。
    ///
    /// # 契約
    /// - 後: 機械のフォントなら跡 `trace`、他のフォントなら [`Gdi::font_used`] と同じ @test(sake::gdi gdi::machine_font_traces_match_windows_until_kana_is_drawn) @test(sake::guests textkeep::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, Trace))]
    pub(super) fn text_used(&mut self, dc: u32, trace: Trace) {
        let trace = if super::TextDc::new(self, "font_used", dc).is_ok_and(|dc| sysfont_of(self, dc).is_some()) { trace } else { Trace::Kept };
        self.leave(dc, trace);
    }

    /// DC `dc` のフォントを ClearType で使っていれば、跡 `trace` を残す。
    ///
    /// # 契約
    /// - 後: ClearType で使っていなければ何もしない。もう [`Trace::Kept`] なら変えない @test(sake::guests textkeep::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, Trace))]
    fn leave(&mut self, dc: u32, trace: Trace) {
        let clear = self.smooth_of(dc) == Ok(Smooth::Clear);
        if clear && let Some(state) = self.dc_state_mut(Hgdi(dc)) && state.font.trace != Trace::Kept {
            state.font.trace = trace;
        }
    }
}

#[cfg(kani)]
mod proofs;
