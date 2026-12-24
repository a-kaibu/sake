//! 字の平滑化の形と、DC に選んだフォントがどの形で使われているか。
//!
//! 字の幅の関数の答える前後の隙間は、字をどう描くかで変わる。描く形はフォントの品質と、DC の選んでいる面の画素の深さで決まるが、
//! ClearType の品質のフォントは、16 ビット以上の面を選んでいる間に一度使うと、浅い面へ替えても、他のフォントを選ぶまで ClearType のまま残る
//! (CI の Windows で測った。guest/textink.golden と guest/textkeep.golden)。

use super::font::Font;
use super::system::CLEARTYPE_QUALITIES;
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

impl Smooth {
    /// 品質 `quality` のフォントを、色の深い面 (`deep`) か、ClearType で使った後 (`kept`) に使うときの形。
    ///
    /// # 契約
    /// - 拒む: 測っていない品質なら `None`
    /// - 後: NONANTIALIASED はいつも白黒、ANTIALIASED は深い面だけ灰色、ClearType の品質は深い面か使った後なら ClearType、他は白黒 @kani(gdi_smooth_forms) @test(sake::guests textkeep::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 品質はどの値でも (場合を分けるだけ)
    #[flux_rs::spec(fn(u8, bool, bool) -> Option<Smooth>)]
    fn of(quality: u8, deep: bool, kept: bool) -> Option<Smooth> {
        if quality == NONANTIALIASED || quality == ANTIALIASED && !deep {
            Some(Smooth::Bilevel)
        } else if quality == ANTIALIASED {
            Some(Smooth::Gray)
        } else if CLEARTYPE_QUALITIES.contains(&quality) {
            Some(if deep || kept { Smooth::Clear } else { Smooth::Bilevel })
        } else {
            None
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChosenFont {
    /// 選んでいるフォント。
    handle: Hgdi,
    /// ClearType で使ったか。
    kept: bool,
}

impl ChosenFont {
    /// 選んだばかりのフォント。
    ///
    /// # 契約
    /// - 後: まだ使っていない `handle` @test(sake::guests textkeep::the_default_host_matches_windows)
    pub const fn new(handle: Hgdi) -> ChosenFont {
        ChosenFont { handle, kept: false }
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
    /// - 拒む: DC でないか、生きたフォントでないか、測っていない品質なら `None`
    /// - 後: 品質と面の深さと、選んでから ClearType で使ったかで決まる [`Smooth::of`] @test(sake::guests textkeep::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u32) -> Option<Smooth>)]
    pub(in crate::win) fn smooth_of(&self, dc: u32) -> Option<Smooth> {
        let state = self.dc_ref(Hgdi(dc))?;
        let logical = self.live_font(state)?;
        Smooth::of(logical.quality(), self.is_deep(state), state.font.kept)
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
        let clear = self.smooth_of(dc) == Some(Smooth::Clear);
        if clear && let Some(state) = self.dc_state_mut(Hgdi(dc)) {
            state.font.kept = true;
        }
    }
}

#[cfg(kani)]
mod proofs;
