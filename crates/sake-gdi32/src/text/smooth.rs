//! 字の平滑化の形と、DC に選んだフォントがどの形で使われているか。
//!
//! 字の幅の関数の答える前後の隙間は、字をどう描くかで変わる。描く形はフォントの品質と、DC の選んでいる面の画素の深さで決まるが、
//! ClearType の品質のフォントは、16 ビット以上の面を選んでいる間に一度使うと、浅い面へ替えても、他のフォントを選ぶまで ClearType のまま残る
//! (CI の Windows で測った。guest/textink.golden と guest/textkeep.golden)。機械のフォントの仮名や漢字を描くか寸法を読むだけの使い方は、
//! 残すときと残さないときがある ([`Trace::Unsettled`]。guest/textfade.golden)。

pub use sake_gdi32_core::smooth::Smooth;
pub(super) use sake_gdi32_core::smooth::{Unsmooth, bytes_trace, text_trace};
pub(super) use sake_gdi32_core::state::Trace;
use super::font::Font;
use super::sysfont_of;
use crate::surface::Depth;
use crate::{Bitmap, DcState, Format, Gdi, Hgdi, Life, Object, Surface};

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
        match state.surface() {
            Surface::Window(_) | Surface::Frame(_) | Surface::Screen => true,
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
    #[flux_rs::spec(fn(&Self, u32) -> Result<Smooth, Unsmooth>)]
    pub(crate) fn smooth_of(&self, dc: u32) -> Result<Smooth, Unsmooth> {
        let state = self.dc_ref(Hgdi(dc)).ok_or(Unsmooth::Unmeasured)?;
        let logical = self.live_font(state).ok_or(Unsmooth::Unmeasured)?;
        Smooth::of(logical.quality(), self.is_deep(state), state.font.trace)
    }

    /// DC `dc` のフォントを、字の形を決める関数で使った。
    ///
    /// # 契約
    /// - 後: ClearType で使えば、他のフォントを選ぶまで ClearType のまま。他は何もしない @test(sake::guests textkeep::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32))]
    pub(crate) fn font_used(&mut self, dc: u32) {
        self.leave(dc, Trace::Kept);
    }

    /// DC `dc` のフォントで、機械のフォントなら跡 `trace` を残す文字列を描いたか、その寸法を読んだ。
    ///
    /// # 契約
    /// - 後: 機械のフォントなら跡 `trace`、他のフォントなら [`Gdi::font_used`] と同じ @test(sake::gdi gdi::machine_font_traces_match_windows_until_kana_is_drawn) @test(sake::guests textkeep::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32, Trace))]
    pub(super) fn text_used(&mut self, dc: u32, trace: Trace) {
        let trace = if super::TextDc::new(self, "font_used", dc).is_ok_and(|dc| sysfont_of(self, dc).is_some()) { trace } else { Trace::Kept };
        self.leave(dc, trace);
    }

    /// DC `dc` のフォントを ClearType で使っていれば、跡 `trace` を残す。
    ///
    /// # 契約
    /// - 後: ClearType で使っていなければ何もしない。もう [`Trace::Kept`] なら変えない @test(sake::guests textkeep::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32, Trace))]
    fn leave(&mut self, dc: u32, trace: Trace) {
        let clear = self.smooth_of(dc) == Ok(Smooth::Clear);
        if clear && let Some(state) = self.dc_state_mut(Hgdi(dc)) && state.font.trace != Trace::Kept {
            state.font.trace = trace;
        }
    }
}

