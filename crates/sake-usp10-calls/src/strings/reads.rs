//! ScriptStringAnalyse の結果を読む関数と、手放す関数。
//!
//! 答えは Windows 実機 (guest/uspstr.golden) で測った。

use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::Answer;
use sake_winapi::step::Halt;
use crate::cases::Usp10Case;
use crate::Uniscribe;
use crate::refused;
use crate::cleared;
use sake_usp10_core::places::{Base, Kept};
use sake_usp10_core::string::{Span, char_at, place};

use super::{BREAKS_AT, CHARS_AT, E_FAIL, Run, StringHandle};
use crate::memory::{read_slot, write_slot, write_steps};
use crate::position::{CharIndex, Offset, Trailing, stops_of};
use crate::script::{E_INVALIDARG, S_OK};

/// 結果 `string` のグリフ。
///
/// # 契約
/// - 拒む: 作っていない結果か、グリフを求めていない結果なら `Refused` (Windows は使えない番地を読む)
/// - 後: 残した部分と幅 @test(sake::guests uspstr::the_default_host_matches_windows)
pub(crate) fn run_of(view: &dyn Uniscribe, string: u32) -> Result<&Run, Halt> {
    let found = view.own().strings.get(&string).ok_or(refused(Usp10Case::UnknownString))?;
    found.run.as_ref().ok_or(refused(Usp10Case::StringWithoutGlyphs))
}

impl Run {
    /// 部分ごとの、文字の番号と数と止まる所。
    ///
    /// # 契約
    /// - 後: 部分の順の [`Span`] @test(sake::guests uspstr::the_default_host_matches_windows)
    pub(crate) fn spans(&self) -> Vec<Span> {
        self.parts.iter().map(|part| Span { at: part.at, len: part.glyphs.len(), stops: stops_of(part.script) }).collect()
    }
}

/// ScriptStringFree: 結果を手放して NULL にする。
///
/// # 契約
/// - 拒む: 読めない場所、作っていない結果、書けない場所なら `Refused`
/// - 後: NULL の場所と NULL の結果は E_INVALIDARG。他は手放して場所を 0 にし、S_OK (ScriptStringXtoCP の断った結果なら E_FAIL)。最後のエラーは変えない @test(sake::guests uspstr::the_default_host_matches_windows)
pub fn script_string_free(view: &mut dyn Uniscribe, (at,): (WordOut,)) -> Result<Answer, Halt> {
    if at.at().get() == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let string = read_slot(view, at)?;
    if string == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let found = view.own_mut().strings.remove(&string).ok_or(refused(Usp10Case::UnknownString))?;
    if !view.give(string)? {
        return Err(refused(Usp10Case::UnknownString));
    }
    write_slot(view, at, 0)?;
    Ok(Answer::new(if found.refused { E_FAIL } else { S_OK }))
}

/// ScriptStringGetLogicalWidths: 残した文字ごとの幅。
///
/// # 契約
/// - 拒む: [`run_of`] の拒むもの、書けない出力先なら `Refused`
/// - 後: NULL の引数は E_INVALIDARG で最後のエラーを変えない。他は幅を書いて最後のエラーを 0 にし、S_OK @test(sake::guests uspstr::the_default_host_matches_windows)
pub fn script_string_get_logical_widths(view: &mut dyn Uniscribe, (StringHandle(string), out): (StringHandle, Va)) -> Result<Answer, Halt> {
    let out = out.get();
    if string == 0 || out == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let widths = run_of(view, string)?.widths.clone();
    write_steps(view, out, &widths)?;
    Ok(cleared(S_OK))
}

/// ScriptStringCPtoX: 文字の前か後ろの境目の位置。
///
/// # 契約
/// - 拒む: [`run_of`] の拒むもの、溢れる幅、書けない出力先なら `Refused`
/// - 後: NULL の引数は E_INVALIDARG で最後のエラーを変えない。他は最後のエラーを 0 にして、残した文字の数以上の番号は、幅を余らせた切り詰めが部分の境目で終わっていれば、残さなかった最初の部分を文字列の始めの幅で測った位置 (部分の後ろは部分の終わり)、他は E_INVALIDARG、負の番号は 0、他は [`place`] を書いて S_OK @test(sake::guests uspstr::the_default_host_matches_windows)
pub fn script_string_cp_to_x(view: &mut dyn Uniscribe, (StringHandle(string), CharIndex(at), Trailing(trailing), out): (StringHandle, CharIndex, Trailing, Va)) -> Result<Answer, Halt> {
    let out = out.get();
    if string == 0 || out == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let run = run_of(view, string)?;
    let x = match usize::try_from(at) {
        Err(_) => 0,
        Ok(at) if at < run.widths.len() => place(&run.spans(), &run.widths, at, trailing != 0).ok_or(refused(Usp10Case::TooWide))?,
        Ok(at) if !run.dropped.is_empty() => {
            let end = Kept(run.widths.len()).dropped_before(at, trailing != 0);
            run.dropped.iter().take(end).sum()
        }
        Ok(_) => return Ok(cleared(E_INVALIDARG)),
    };
    write_steps(view, out, &[x])?;
    Ok(cleared(S_OK))
}

/// ScriptStringXtoCP: 位置にある文字の番号と、文字の後ろの半分か。
///
/// # 契約
/// - 拒む: [`run_of`] の拒むもの、溢れる幅、書けない出力先なら `Refused`
/// - 後: NULL の結果は E_INVALIDARG で最後のエラーを変えない。他は最後のエラーを 0 にして、NULL の出力先と、残した文字の無い結果の 0 以上の位置は E_INVALIDARG (手放すときに E_FAIL を答えるようになる)、他は [`char_at`] の二つを書いて S_OK @test(sake::guests uspstr::the_default_host_matches_windows)
pub fn script_string_x_to_cp(view: &mut dyn Uniscribe, (StringHandle(string), Offset(x), out, trailing): (StringHandle, Offset, Va, Va)) -> Result<Answer, Halt> {
    let (out, trailing) = (out.get(), trailing.get());
    if string == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let run = run_of(view, string)?;
    let answered = out != 0 && trailing != 0 && (x < 0 || !run.widths.is_empty());
    let (at, half) = char_at(&run.spans(), &run.widths, x).ok_or(refused(Usp10Case::TooWide))?;
    if !answered {
        if let Some(string) = view.own_mut().strings.get_mut(&string) {
            string.refused = true;
        }
        return Ok(cleared(E_INVALIDARG));
    }
    write_steps(view, out, &[at])?;
    write_steps(view, trailing, &[half])?;
    Ok(cleared(S_OK))
}

/// 結果 `string` のブロックの中の番地。
///
/// # 契約
/// - 拒む: 作っていない結果なら `Refused`
/// - 後: NULL の結果は 0。切れ目 (`BREAKS_AT`) は、求めていなければ 0。最後のエラーは変えない @test(sake::guests uspstr::the_default_host_matches_windows)
fn inside(view: &dyn Uniscribe, string: u32, at: u32) -> Result<Answer, Halt> {
    if string == 0 {
        return Ok(Answer::new(0));
    }
    let found = view.own().strings.get(&string).ok_or(refused(Usp10Case::UnknownString))?;
    if at == BREAKS_AT && !found.broken {
        return Ok(Answer::new(0));
    }
    Ok(Answer::new(Base(string).wrapping(at)))
}

/// ScriptString_pSize: 寸法の番地。
///
/// # 契約
/// - 拒む: [`inside`] の拒むもの
/// - 後: 全体の幅と行の高さの番地 @test(sake::guests uspstr::the_default_host_matches_windows)
pub fn script_string_size(view: &mut dyn Uniscribe, (StringHandle(string),): (StringHandle,)) -> Result<Answer, Halt> {
    inside(view, string, 0)
}

/// ScriptString_pcOutChars: 文字の数の番地。
///
/// # 契約
/// - 拒む: [`inside`] の拒むもの
/// - 後: SSA_CLIP か SSA_FULLMEASURE なら幅に収まる文字の数、他は全ての文字の数の番地 @test(sake::guests uspstr::the_default_host_matches_windows)
pub fn script_string_out_chars(view: &mut dyn Uniscribe, (StringHandle(string),): (StringHandle,)) -> Result<Answer, Halt> {
    inside(view, string, CHARS_AT)
}

/// ScriptString_pLogAttr: 切れ目の並びの番地。
///
/// # 契約
/// - 拒む: [`inside`] の拒むもの
/// - 後: 文字ごとの SCRIPT_LOGATTR の番地。SSA_BREAK で求めていなければ 0 @test(sake::guests uspstr::the_default_host_matches_windows)
pub fn script_string_log_attr(view: &mut dyn Uniscribe, (StringHandle(string),): (StringHandle,)) -> Result<Answer, Halt> {
    inside(view, string, BREAKS_AT)
}
