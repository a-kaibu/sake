//! 文字の番号と横の位置の対応 (ScriptCPtoX と ScriptXtoCP)。
//!
//! 答えは Windows 実機 (guest/uspmath.golden) で測った。

use sake_winapi::guest::Va;
use sake_winapi::step::Answer;
use sake_winapi::step::Halt;
use crate::cases::Usp10Case;
use crate::Uniscribe;
use crate::refused;
use crate::cleared;
use sake_usp10_core::places::script_of;
use sake_usp10_core::position::{Line, Stops};

use crate::memory::{read_steps, read_unit, read_units, write_steps};
use crate::script::{E_INVALIDARG, S_OK, SCRIPTS};

sake_winapi::word_args! {
    i32, u32::cast_signed;
    /// 文字の番号。
    CharIndex,
    /// 文字の後ろの境目か。
    Trailing,
    /// 部分の文字の数。
    CharCount,
    /// 部分のグリフの数。
    PartGlyphs,
    /// 部分の左からの位置。
    Offset,
}
sake_winapi::portable_low!(CharIndex, Trailing, CharCount, PartGlyphs, Offset);

/// SCRIPT_ANALYSIS の fRTL。
const RIGHT_TO_LEFT: u16 = 0x400;

/// ScriptCPtoX と ScriptXtoCP の、部分の形の引数: 文字の数・グリフの数・文字ごとの塊・見え方・進み・SCRIPT_ANALYSIS。
type Shape = (CharCount, PartGlyphs, Va, Va, Va, Va);

/// SCRIPT_PROPERTIES の最初の語の fNeedsCaretInfo。
const NEEDS_CARET: u32 = 0x8_0000;

/// 種類 `script` の文字の部分の、塊の中の止まる所。
///
/// # 契約
/// - 後: SCRIPT_PROPERTIES の fNeedsCaretInfo の種類は塊の両端だけ、他はどこでも @test(sake::guests uspmath::the_default_host_matches_windows)
pub(crate) fn stops_of(script: u16) -> Stops {
    let caret = SCRIPTS.get(usize::from(script)).and_then(|words| words.first()).is_some_and(|word| word & NEEDS_CARET != 0);
    if caret { Stops::Ends } else { Stops::Every }
}

/// 引数の形の部分の、文字と位置の対応。
///
/// # 契約
/// - 拒む: 読めない引数、負の進み、[`Line::new`] の拒む並びなら `Refused`
/// - 後: 文字と位置の対応 @test(sake::guests uspmath::the_default_host_matches_windows)
/// - 失敗: 変えうる view — 読むために借りる
fn line_of(view: &mut dyn Uniscribe, (CharCount(chars), PartGlyphs(glyphs), clusters, _, steps, analysis): Shape) -> Result<Line, Halt> {
    let clusters = read_units(view, clusters.get(), chars.cast_unsigned())?;
    let steps = read_steps(view, steps.get(), glyphs.cast_unsigned())?;
    let analysis = read_unit(view, analysis.get())?;
    if steps.iter().any(|step| *step < 0) {
        return Err(refused(Usp10Case::UnmeasuredClusters));
    }
    Line::new(&clusters, &steps, analysis & RIGHT_TO_LEFT != 0, stops_of(script_of(analysis))).ok_or(refused(Usp10Case::UnmeasuredClusters))
}

/// 部分の形の引数に NULL があるか。
///
/// # 契約
/// - 後: 塊・見え方・進み・SCRIPT_ANALYSIS のどれかが NULL なら真 @test(sake::guests uspmath::the_default_host_matches_windows)
const fn is_missing((_, _, clusters, visible, steps, analysis): Shape) -> bool {
    clusters.get() == 0 || visible.get() == 0 || steps.get() == 0 || analysis.get() == 0
}

/// ScriptCPtoX: 文字の前か後ろの境目の位置。
///
/// # 契約
/// - 拒む: [`line_of`] の拒むもの、収まらない位置、書けない出力先なら `Refused`
/// - 後: NULL の引数は E_INVALIDARG で最後のエラーを変えず、0 文字は E_INVALIDARG で最後のエラーを 0 にする。他は [`Line::place`] を書いて最後のエラーを 0 にし、S_OK @test(sake::guests uspmath::the_default_host_matches_windows)
pub fn script_cp_to_x(view: &mut dyn Uniscribe, (CharIndex(at), Trailing(trailing), chars, glyphs, clusters, visible, steps, analysis, out): (CharIndex, Trailing, CharCount, PartGlyphs, Va, Va, Va, Va, Va)) -> Result<Answer, Halt> {
    let shape = (chars, glyphs, clusters, visible, steps, analysis);
    if is_missing(shape) || out.get() == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    if chars.0 == 0 {
        return Ok(cleared(E_INVALIDARG));
    }
    let x = line_of(view, shape)?.place(at, trailing != 0).ok_or(refused(Usp10Case::TooWide))?;
    write_steps(view, out.get(), &[x])?;
    Ok(cleared(S_OK))
}

/// ScriptXtoCP: 位置にある文字の番号と、文字の後ろの半分か。
///
/// # 契約
/// - 拒む: [`line_of`] の拒むもの、収まらない位置、書けない出力先なら `Refused`
/// - 後: NULL の引数は E_INVALIDARG で最後のエラーを変えず、0 文字は E_INVALIDARG で最後のエラーを 0 にする。他は [`Line::char_at`] の二つを書いて最後のエラーを 0 にし、S_OK @test(sake::guests uspmath::the_default_host_matches_windows)
pub fn script_x_to_cp(view: &mut dyn Uniscribe, (Offset(x), chars, glyphs, clusters, visible, steps, analysis, out, trailing): (Offset, CharCount, PartGlyphs, Va, Va, Va, Va, Va, Va)) -> Result<Answer, Halt> {
    let shape = (chars, glyphs, clusters, visible, steps, analysis);
    if is_missing(shape) || out.get() == 0 || trailing.get() == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    if chars.0 == 0 {
        return Ok(cleared(E_INVALIDARG));
    }
    let (at, half) = line_of(view, shape)?.char_at(x).ok_or(refused(Usp10Case::TooWide))?;
    write_steps(view, out.get(), &[at])?;
    write_steps(view, trailing.get(), &[half])?;
    Ok(cleared(S_OK))
}
