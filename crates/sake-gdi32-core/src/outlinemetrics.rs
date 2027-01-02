//! GetOutlineTextMetricsA: 機械のフォントの OUTLINETEXTMETRICA (と、GetOutlineTextMetricsW の返す OUTLINETEXTMETRICW の並び)。
//!
//! 日本語版 Windows 実機 (guest/outlinetm.ja-golden、msgothic.ttc の三つの面) で測った規則: 寸法の欄は表の値を
//! 大きさにして半分を 0 から遠い方へ丸めた画素 (負の半分は guest/widefont.ja-golden の 64 画素の外枠の左 -62.5 が -63)、otmsCapEmHeight は em の半分、otmsXHeight は em の四分の一。太字の合成は寸法を変えず、
//! fsSelection だけを BOLD にする。文字列は面の名前表の、既定のコードページの言語の (ファミリ・全体・形・識別) で、
//! 212 バイトの構造体の後ろに NUL で終わる ANSI のバイトで並ぶ。
//! - 出力先が NULL なら、大きさの引数に関わらず文字列までの大きさを返す。
//! - 大きさ 0 は 0、212 までは構造体の初めのその大きさ (otmSize もその大きさ、文字列の位置は 0) を書いてその大きさを返す。
//! - 大きさ 1 から 3 では otmSize が入らず、書いたバイトは OUTLINETEXTMETRICW の全体の大きさの下のバイト。
//! - 文字列までの大きさ以上なら全てを書く。

use sake_winapi::args::{DataLength, Hdc};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::cases::Gdi32Case;
use crate::dc::Hgdi;
use crate::lettering::{Lettered, refused, system_halt, translated, written};
use crate::textmetrics::system_longs;
use crate::typeface::system::{self, SHIFTJIS_CHARSET};
use crate::typeface::wire;
use crate::fonted;
use sake_kernel32_core::codepage::CodePage;

mod layout;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use self::layout::{Outline, sized_bytes, whole, wide_whole};

/// OUTLINETEXTMETRICA の、文字列の前の大きさ。
const FIXED_LEN: usize = 212;
/// OUTLINETEXTMETRICW の、文字列の前の大きさ。
const WIDE_FIXED_LEN: usize = 216;
/// 文字列の位置の 4 つの欄の始まり。
const OFFSETS_AT: usize = 196;
/// GetOutlineTextMetricsW の、大きさの足りない出力先の測った大きさ。
const TRUNCATED: u32 = 212;

/// 大きさ `room` の出力先への答え。
#[derive(Debug, PartialEq, Eq)]
enum Fit {
    /// otmSize も入らない: OUTLINETEXTMETRICW の大きさの下のこのバイト数を書く。
    Sliver(usize),
    /// この大きさの初めの部分だけを書く (文字列の位置は 0)。
    Head(usize),
    /// 全体を書く。
    Whole,
    /// 構造体は入るが文字列が入らない (ERROR_CAN_NOT_COMPLETE)。
    Short,
}

/// 全体の大きさ `total` を大きさ `room` の出力先へどう書くか。
///
/// # 契約
/// - 後: `total` 以上なら全体、3 以下なら `Sliver`、212 以下なら初めの `room` バイト、その間は `Short` @kani(gdi_outline_fits) @test(sake::guests japan::outlinetm::the_japanese_host_matches_windows)
const fn fit(total: usize, room: usize) -> Fit {
    if room >= total {
        Fit::Whole
    } else if room < 4 {
        Fit::Sliver(room)
    } else if room <= FIXED_LEN {
        Fit::Head(room)
    } else {
        Fit::Short
    }
}

/// `GetOutlineTextMetricsA(DC, 大きさ, 出力先)`。
///
/// # 契約
/// - 拒む: DC でないハンドル、機械のフォントでないフォント、[`whole`] の拒むもの、書けない出力先
/// - 後: NULL の DC は 0 と ERROR_INVALID_HANDLE。他は出力先が NULL なら全体の大きさ、[`fit`] の部分を書いてその大きさ。文字列だけが入らなければ otmSize と文字列の位置を 0 にした構造体を書いて 0 と ERROR_CAN_NOT_COMPLETE。他は最後のエラーを変えない @test(a_dc_is_needed_for_the_outline_metrics) @test(sake::guests japan::outlinetm::the_japanese_host_matches_windows)
pub fn get_outline_text_metrics_a(mut lent: Lettered<'_>, (dc, room, out): (Hdc, DataLength, Va)) -> Result<Answer, Halt> {
    lent.fonts.used(Hgdi(dc.0));
    if dc.0 == 0 {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, 0));
    }
    translated(lent.fonts, dc.0)?;
    let (face, logical) = fonted::system_face(lent.fonts, dc.0).ok_or_else(|| refused(Gdi32Case::UnmeasuredSystemFont))?;
    let Outline { ansi: bytes, total, wide_total } = whole(lent.fonts.files(), face, logical, lent.code_page).map_err(system_halt)?;
    if out.get() == 0 {
        return Ok(Answer::new(total));
    }
    let (bytes, reply) = match fit(bytes.len(), sake_num::host_len(room.0)) {
        Fit::Whole => (bytes, Some(total)),
        Fit::Sliver(len) => {
            let mut bytes = sized_bytes(bytes, wide_total);
            bytes.truncate(len);
            (bytes, Some(room.0))
        }
        Fit::Head(len) => (head(bytes, room.0, len), Some(room.0)),
        Fit::Short => (head(bytes, 0, FIXED_LEN), None),
    };
    written(&mut lent.guest, out, &bytes)?;
    match reply {
        Some(size) => Ok(Answer::new(size)),
        None => Ok(Answer::fail(WinError::CAN_NOT_COMPLETE, 0)),
    }
}

/// `GetOutlineTextMetricsW(DC, 大きさ, 出力先)`。
///
/// 日本語の Windows (808 の PC、guest/widefont.ja-golden) で、体験版 47d8 と同じ高さ 64・幅 32・太さ 100・文字集合
/// DEFAULT_CHARSET・品質 PROOF の「ＭＳ ゴシック」を 8 ビットの DIB の DC に選んで測った。測った形
/// ([`system::bilevel::measured`]) の他は断る。
///
/// # 契約
/// - 拒む: DC でないハンドル、機械のフォントでないか測った形 ([`system::bilevel::measured`]) でないフォント、932 でない画面、SHIFTJIS_CHARSET (932 の DEFAULT_CHARSET も) の他の文字集合、
///   NULL の出力先の 0 でない大きさ、216 と名前の全体の大きさと 212 の他の大きさ、書けない出力先
/// - 後: 出力先が NULL なら全体の大きさ。他は大きさの分だけ書いて、大きさ (全体が収まれば全体の大きさ) を返す。最後のエラーは変えない @test(a_dc_is_needed_for_the_outline_metrics) @test(sake::guests japan::widefont::the_japanese_host_matches_windows)
pub fn get_outline_text_metrics_w(mut lent: Lettered<'_>, (dc, size, out): (Hdc, DataLength, Va)) -> Result<Answer, Halt> {
    lent.fonts.used(Hgdi(dc.0));
    let unmeasured = || refused(Gdi32Case::UnmeasuredWideFont);
    if lent.fonts.state(Hgdi(dc.0)).is_none() {
        return Err(refused(Gdi32Case::NotDc));
    }
    translated(lent.fonts, dc.0)?;
    let code_page = lent.code_page;
    let (at, logical) = fonted::system_face(lent.fonts, dc.0).ok_or_else(unmeasured)?;
    let files = lent.fonts.files();
    let found = system::bilevel::measured(files, at, logical).map_err(system_halt)?;
    let m = system::metrics(files, at, logical).map_err(system_halt)?;
    if m.charset != SHIFTJIS_CHARSET || code_page != CodePage::Japanese {
        return Err(unmeasured());
    }
    let chars = m.chars.wide(m.charset, code_page).ok_or_else(unmeasured)?;
    let text = wire::textmetricw_bytes(wire::longs(system_longs(&m)).ok_or_else(unmeasured)?, chars, [m.italic, 0, 0, m.pitch_and_family, m.charset]);
    let bytes = wide_whole(found.face, found.size.square().ok_or_else(unmeasured)?, found.bold, &text, code_page).map_err(system_halt)?;
    let whole = u32::try_from(bytes.len()).map_err(|_| unmeasured())?;
    match (out.get() == 0, size.0) {
        (true, 0) => Ok(Answer::new(whole)),
        (false, size) if size == whole || size == TRUNCATED => {
            let part = usize::try_from(size).ok().and_then(|size| bytes.get(..size)).ok_or_else(unmeasured)?;
            written(&mut lent.guest, out, part)?;
            Ok(Answer::new(size))
        }
        _ => Err(unmeasured()),
    }
}

/// 文字列の位置を 0 にした構造体の初めの `len` バイト (otmSize は `size`)。
///
/// # 契約
/// - 後: 212 バイトまでの `len` バイト @test(sake::guests japan::outlinetm::the_japanese_host_matches_windows)
fn head(mut bytes: Vec<u8>, size: u32, len: usize) -> Vec<u8> {
    bytes.truncate(FIXED_LEN);
    for byte in bytes.iter_mut().skip(OFFSETS_AT) {
        *byte = 0;
    }
    let mut bytes = sized_bytes(bytes, size);
    bytes.truncate(len);
    bytes
}
