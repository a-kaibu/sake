//! ANSI の文字列の幅と高さ: GetTextExtentPoint32A・GetTextExtentPointA・GetTextExtentExPointA。
//!
//! Windows 実機で測った規則:
//! - GetTextExtentPointA は GetTextExtentPoint32A と同じ答え (808 の guest/wiztext.ja-golden)。
//! - 空でない並びを測ると最後のエラーが 0 になる。空の並びは変えない (同じ出力)。
//! - ビットマップの書体の ASCII だけの並びは、Windows が覚えた幅で答えられると最後のエラーを変えない。プロセスで初めてなら必ず覚えて
//!   いないので 0 になる (guest/extfirst.ja-golden)。先に他の測り方をした後は、覚えているかがハンドルの値で決まり、実行のたびに変わる
//!   (docs/measured/gdi32.md)。sake は覚えていたときの答えを選ぶ。

use sake_geom::Size;
use sake_num::{Absent, OrAbsent, host_len};
use sake_save::Save;
use sake_winapi::args::{DataLength, Extent, Hdc};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, OrFault as _, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::Gdi32Case;
use crate::dc::Hgdi;
use crate::fonted::{default_font, memfont, memfont_halt, raster};
use crate::lettering::{Lettered, Lettering, refused, translated, written, written_true};
use crate::ruler::{Ruler, raster_ends, size};
use crate::runs::fitting;
use crate::smooth::bytes_trace;
use crate::stockraster::Raster;
use crate::typeface::{metrics, truetype, wire};

#[cfg(test)]
mod tests;

/// プロセスが字の並びを測ったか。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Measured(bool);

impl Measured {
    /// 空でない字の並びを測ったことにし、その測り方が最後のエラーを 0 にするかを返す。
    ///
    /// # 契約
    /// - 後: `cached` (覚えた幅で答えられる並び) でないか、プロセスで初めてなら真。測った後になる @kani(gdi_extent_first) @test(the_first_measure_always_clears) @test(sake::guests japan::extfirst::the_japanese_host_matches_windows)
    pub const fn clears_error(&mut self, cached: bool) -> bool {
        let first = !self.0;
        self.0 = true;
        !cached || first
    }
}

/// 測る文字列 `text` の `len` バイト。
fn read_text(guest: &mut Guest<'_>, text: Va, len: u32) -> Result<Vec<u8>, Halt> {
    if len.cast_signed() < 0 {
        return Err(refused(Gdi32Case::NegativeLength));
    }
    if len == 0 {
        return Ok(Vec::new());
    }
    let len = usize::try_from(len).map_err(|_| refused(Gdi32Case::TooWide))?;
    guest.read_vec(text, len).or_fault()?.map_err(|_fault| refused(Gdi32Case::UnreadableString))
}

/// 覚えた幅で答えられる並びか (ビットマップの書体の ASCII)。
fn cached(fonts: &dyn Lettering, dc: u32, bytes: &[u8]) -> Result<bool, Halt> {
    Ok(memfont(fonts, dc).is_none() && bytes.is_ascii() && matches!(Ruler::of(fonts, dc)?, Some(Ruler::Raster)))
}

/// GetTextExtentPoint32A と GetTextExtentPointA: 幅と高さを SIZE に書いて TRUE。
///
/// NULL の DC は ERROR_INVALID_HANDLE で FALSE。空の文字列は高さも 0。空でない並びを測ると、機械のフォントに使った跡
/// ([`bytes_trace`]) が残り、最後のエラーは [`Measured::clears_error`] のとき 0、他は変えない。
///
/// # Errors
///
/// NULL でも DC でもないハンドル、負の長さ、読めない文字列、測っていないフォントと字、書けない出力先。
pub fn get_text_extent_point32_a(mut lent: Lettered<'_>, (dc, text, len, out): (Hdc, Va, DataLength, Va)) -> Result<Answer, Halt> {
    let (dc, len) = (dc.0, len.0);
    if dc == 0 {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, 0));
    }
    let bytes = read_text(&mut lent.guest, text, len)?;
    if !bytes.is_empty() {
        lent.fonts.text_used(Hgdi(dc), bytes_trace(&bytes));
    }
    let (width, line) = size(lent.fonts, dc, &bytes)?;
    let height = if len == 0 { 0 } else { line };
    written(&mut lent.guest, out, &wire::size_bytes(Size { width, height }))?;
    if len == 0 {
        return Ok(Answer::new(1));
    }
    let cached = cached(lent.fonts, dc, &bytes)?;
    Ok(if lent.fonts.measured(cached) { Answer::fail(WinError::SUCCESS, 1) } else { Answer::new(1) })
}

/// 文字列の幅と行の高さと、各バイトまでの累積の幅。
struct Spanned {
    /// 全体の幅。
    total: i64,
    /// 行の高さ。
    height: i64,
    /// バイトごとの終わりの幅。
    ends: Vec<i64>,
}

/// DC `dc` のフォント (メモリ・点の文字・SYSTEM_FONT) で測った `text`。`cumulative` は累積の幅が要るか。
fn spanned(fonts: &dyn Lettering, dc: u32, text: &[u8], cumulative: bool) -> Result<Spanned, Halt> {
    let extra = || fonts.state(Hgdi(dc)).map(|state| state.attributes.extra()).ok_or_else(|| refused(Gdi32Case::NotDc));
    if let Some((ttf, logical)) = memfont(fonts, dc) {
        let measured = metrics::measure_memfont(ttf, logical, text, i64::from(extra()?), cumulative).map_err(memfont_halt)?;
        let m = truetype::metrics(ttf, logical).ok_or_else(|| refused(Gdi32Case::FontSizeUndetermined))?;
        return Ok(Spanned { total: measured.width, height: m.first().copied().absent(Absent::Empty, 0), ends: measured.cumulative_by_byte });
    }
    if let Some(font) = raster(fonts, dc) {
        let ends = raster_ends(font, text, extra()?)?;
        let [height, ..] = font.longs;
        return Ok(Spanned { total: ends.last().copied().absent(Absent::Empty, 0), height, ends });
    }
    let measured = metrics::measure_system(text, cumulative).ok_or_else(|| refused(Gdi32Case::ControlCharacter))?;
    Ok(Spanned { total: i64::from(measured.width.cast_signed()), height: i64::from(metrics::HEIGHT), ends: measured.cumulative_by_byte })
}

/// GetTextExtentExPointA: 最大の幅に収まるバイト数と、各バイトまでの累積の幅と、全体の寸法。
///
/// NULL の DC は ERROR_INVALID_HANDLE で FALSE。fit が NULL でなければ最大の幅に収まるバイト数を `fit` に、各バイトまでの累積の幅
/// (2 バイト文字は両バイトに同じ値) を収まる分だけ `partial` に。fit が NULL なら最大の幅は無視する。fit と partial は NULL でもよい。
/// size が NULL なら FALSE。1252 の SYSTEM_FONT は、負の最大の幅を限りの無い幅と読む。空でない文字列なら最後のエラーを 0 にする。
///
/// # Errors
///
/// NULL でも DC でもないハンドル、既定でないフォント、負の長さ、読めない文字列、制御文字、書けない出力先。
pub fn get_text_extent_ex_point_a(mut lent: Lettered<'_>, (dc, text, len, maxwidth, fit, partial, out): (Hdc, Va, DataLength, Extent, Va, Va, Va)) -> Result<Answer, Halt> {
    let (dc, len) = (dc.0, len.0);
    if dc == 0 {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, 0));
    }
    translated(lent.fonts, dc)?;
    if raster(lent.fonts, dc).is_none() && memfont(lent.fonts, dc).is_none() {
        default_font(lent.fonts, dc)?;
    }
    if out.get() == 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    let text = read_text(&mut lent.guest, text, len)?;
    if !text.is_empty() {
        lent.fonts.text_used(Hgdi(dc), bytes_trace(&text));
    }
    let endless = maxwidth.0 < 0 && raster(lent.fonts, dc).is_some_and(Raster::is_western_system);
    let found = spanned(lent.fonts, dc, &text, fit.get() != 0 || partial.get() != 0)?;
    let too_wide = || refused(Gdi32Case::TooWide);
    let fitted = if fit.get() == 0 || endless { len } else { u32::try_from(fitting(&found.ends, maxwidth.0)).map_err(|_| too_wide())? };
    if fit.get() != 0 {
        written(&mut lent.guest, fit, &fitted.to_le_bytes())?;
    }
    if partial.get() != 0 {
        let mut bytes = Vec::new();
        for value in found.ends.iter().take(host_len(fitted)) {
            bytes.extend_from_slice(&i32::try_from(*value).map_err(|_| too_wide())?.to_le_bytes());
        }
        written(&mut lent.guest, partial, &bytes)?;
    }
    let long = |value: i64| i32::try_from(value).map_err(|_| too_wide());
    let size = wire::size_bytes(Size { width: long(found.total)?, height: if len == 0 { 0 } else { long(found.height)? } });
    let answer = written_true(&mut lent, out, &size)?;
    Ok(if text.is_empty() { answer } else { Answer::fail(WinError::SUCCESS, 1) })
}
