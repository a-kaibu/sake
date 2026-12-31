//! 字の平滑化の形と、DC に選んだフォントがどの形で使われているか。
//!
//! 字の幅の関数の答える前後の隙間は、字をどう描くかで変わる。描く形はフォントの品質と、DC の選んでいる面の画素の深さで決まるが、
//! ClearType の品質のフォントは、16 ビット以上の面を選んでいる間に一度使うと、浅い面へ替えても、他のフォントを選ぶまで ClearType のまま残る
//! (CI の Windows で測った。guest/textink.golden と guest/textkeep.golden)。機械のフォントの仮名や漢字を描くか寸法を読むだけの使い方は、
//! 残すときと残さないときがある ([`Trace::Unsettled`]。guest/textfade.golden)。

pub use sake_gdi32_core::smooth::Smooth;
pub(super) use sake_gdi32_core::smooth::{Unsmooth, bytes_trace, text_trace};
pub(super) use sake_gdi32_core::state::Trace;
use sake_gdi32_core::fonted;

use super::sysfont_of;
use crate::{Gdi, Hgdi};

impl Gdi {
    /// DC `dc` に選んだフォントの、今の字の作り方。
    ///
    /// # 契約
    /// - 拒む: [`fonted::smooth_of`] の拒むもの
    /// - 後: [`fonted::smooth_of`] の答え @test(sake::guests textkeep::the_default_host_matches_windows)
    pub(crate) fn smooth_of(&self, dc: u32) -> Result<Smooth, Unsmooth> {
        fonted::smooth_of(self, dc)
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

