//! ScriptStringAnalyse の結果を読む関数と、手放す関数。
//!
//! 答えは Windows 実機 (guest/uspstr.golden) で測った。

use sake_usp10_core::places::{Base, Kept};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::portable::WordOut;
use sake::win::error::WinError;
use sake_usp10_core::string::{Span, char_at, place};

use super::{BREAKS_AT, CHARS_AT, E_FAIL, Run, StringHandle, Usp10};
use super::super::memory::{read_slot, write_slot, write_steps};
use super::super::position::{CharIndex, Offset, Trailing, stops_of};
use super::super::script::{E_INVALIDARG, S_OK};
use crate::usp10::cases::Usp10Case;

/// 結果 `string` のグリフ。
///
/// # 契約
/// - 拒む: 作っていない結果か、グリフを求めていない結果なら `Unsupported` (Windows は使えない番地を読む)
/// - 後: 残した部分と幅 @test(sake::guests uspstr::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Ctx<Usp10>, &str, u32) -> Result<&Run, End>)]
pub(in crate::usp10) fn run_of<'a>(ctx: &'a Ctx<'_, '_, Usp10>, api: &'static str, string: u32) -> Result<&'a Run, End> {
    let found = ctx.dll().strings.get(&string).ok_or(unsupported(api, Usp10Case::UnknownString))?;
    found.run.as_ref().ok_or(unsupported(api, Usp10Case::StringWithoutGlyphs))
}

impl Run {
    /// 部分ごとの、文字の番号と数と止まる所。
    ///
    /// # 契約
    /// - 後: 部分の順の [`Span`] @test(sake::guests uspstr::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> Vec<Span>)]
    pub(in crate::usp10) fn spans(&self) -> Vec<Span> {
        self.parts.iter().map(|part| Span { at: part.at, len: part.glyphs.len(), stops: stops_of(part.script) }).collect()
    }
}

/// ScriptStringFree: 結果を手放して NULL にする。
///
/// # 契約
/// - 拒む: 読めない場所、作っていない結果、書けない場所なら `Unsupported`
/// - 後: NULL の場所と NULL の結果は E_INVALIDARG。他は手放して場所を 0 にし、S_OK (ScriptStringXtoCP の断った結果なら E_FAIL)。最後のエラーは変えない @test(sake::guests uspstr::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, (WordOut,)) -> Result<Reply, End>)]
pub(super) fn script_string_free(ctx: &mut Ctx<'_, '_, Usp10>, (at,): (WordOut,)) -> Result<Reply, End> {
    const API: &str = "ScriptStringFree";
    if at.at().get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let string = read_slot(ctx, API, at)?;
    if string == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let found = ctx.dll_mut().strings.remove(&string).ok_or(unsupported(API, Usp10Case::UnknownString))?;
    if !ctx.heap_free(string) {
        return Err(unsupported(API, Usp10Case::UnknownString));
    }
    write_slot(ctx, API, at, 0)?;
    Ok(Reply::Return(if found.refused { E_FAIL } else { S_OK }))
}

/// ScriptStringGetLogicalWidths: 残した文字ごとの幅。
///
/// # 契約
/// - 拒む: [`run_of`] の拒むもの、書けない出力先なら `Unsupported`
/// - 後: NULL の引数は E_INVALIDARG で最後のエラーを変えない。他は幅を書いて最後のエラーを 0 にし、S_OK @test(sake::guests uspstr::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, (StringHandle, Va)) -> Result<Reply, End>)]
pub(super) fn script_string_get_logical_widths(ctx: &mut Ctx<'_, '_, Usp10>, (StringHandle(string), out): (StringHandle, Va)) -> Result<Reply, End> {
    const API: &str = "ScriptStringGetLogicalWidths";
    let out = out.get();
    if string == 0 || out == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let widths = run_of(ctx, API, string)?.widths.clone();
    write_steps(ctx, API, out, &widths)?;
    ctx.fail(WinError::SUCCESS, S_OK)
}

/// ScriptStringCPtoX: 文字の前か後ろの境目の位置。
///
/// # 契約
/// - 拒む: [`run_of`] の拒むもの、溢れる幅、書けない出力先なら `Unsupported`
/// - 後: NULL の引数は E_INVALIDARG で最後のエラーを変えない。他は最後のエラーを 0 にして、残した文字の数以上の番号は、幅を余らせた切り詰めが部分の境目で終わっていれば、残さなかった最初の部分を文字列の始めの幅で測った位置 (部分の後ろは部分の終わり)、他は E_INVALIDARG、負の番号は 0、他は [`place`] を書いて S_OK @test(sake::guests uspstr::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, (StringHandle, CharIndex, Trailing, Va)) -> Result<Reply, End>)]
pub(super) fn script_string_cp_to_x(ctx: &mut Ctx<'_, '_, Usp10>, (StringHandle(string), CharIndex(at), Trailing(trailing), out): (StringHandle, CharIndex, Trailing, Va)) -> Result<Reply, End> {
    const API: &str = "ScriptStringCPtoX";
    let out = out.get();
    if string == 0 || out == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let run = run_of(ctx, API, string)?;
    let x = match usize::try_from(at) {
        Err(_) => 0,
        Ok(at) if at < run.widths.len() => place(&run.spans(), &run.widths, at, trailing != 0).ok_or(unsupported(API, Usp10Case::TooWide))?,
        Ok(at) if !run.dropped.is_empty() => {
            let end = Kept(run.widths.len()).dropped_before(at, trailing != 0);
            run.dropped.iter().take(end).sum()
        }
        Ok(_) => return ctx.fail(WinError::SUCCESS, E_INVALIDARG),
    };
    write_steps(ctx, API, out, &[x])?;
    ctx.fail(WinError::SUCCESS, S_OK)
}

/// ScriptStringXtoCP: 位置にある文字の番号と、文字の後ろの半分か。
///
/// # 契約
/// - 拒む: [`run_of`] の拒むもの、溢れる幅、書けない出力先なら `Unsupported`
/// - 後: NULL の結果は E_INVALIDARG で最後のエラーを変えない。他は最後のエラーを 0 にして、NULL の出力先と、残した文字の無い結果の 0 以上の位置は E_INVALIDARG (手放すときに E_FAIL を答えるようになる)、他は [`char_at`] の二つを書いて S_OK @test(sake::guests uspstr::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, (StringHandle, Offset, Va, Va)) -> Result<Reply, End>)]
pub(super) fn script_string_x_to_cp(ctx: &mut Ctx<'_, '_, Usp10>, (StringHandle(string), Offset(x), out, trailing): (StringHandle, Offset, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ScriptStringXtoCP";
    let (out, trailing) = (out.get(), trailing.get());
    if string == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let run = run_of(ctx, API, string)?;
    let answered = out != 0 && trailing != 0 && (x < 0 || !run.widths.is_empty());
    let (at, half) = char_at(&run.spans(), &run.widths, x).ok_or(unsupported(API, Usp10Case::TooWide))?;
    if !answered {
        if let Some(string) = ctx.dll_mut().strings.get_mut(&string) {
            string.refused = true;
        }
        return ctx.fail(WinError::SUCCESS, E_INVALIDARG);
    }
    write_steps(ctx, API, out, &[at])?;
    write_steps(ctx, API, trailing, &[half])?;
    ctx.fail(WinError::SUCCESS, S_OK)
}

/// 結果 `string` のブロックの中の番地。
///
/// # 契約
/// - 拒む: 作っていない結果なら `Unsupported`
/// - 後: NULL の結果は 0。切れ目 (`BREAKS_AT`) は、求めていなければ 0。最後のエラーは変えない @test(sake::guests uspstr::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Ctx<Usp10>, &str, u32, u32) -> Result<Reply, End>)]
fn inside(ctx: &Ctx<'_, '_, Usp10>, api: &'static str, string: u32, at: u32) -> Result<Reply, End> {
    if string == 0 {
        return Ok(Reply::Return(0));
    }
    let found = ctx.dll().strings.get(&string).ok_or(unsupported(api, Usp10Case::UnknownString))?;
    if at == BREAKS_AT && !found.broken {
        return Ok(Reply::Return(0));
    }
    Ok(Reply::Return(Base(string).wrapping(at)))
}

/// ScriptString_pSize: 寸法の番地。
///
/// # 契約
/// - 拒む: [`inside`] の拒むもの
/// - 後: 全体の幅と行の高さの番地 @test(sake::guests uspstr::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, (StringHandle,)) -> Result<Reply, End>)]
pub(super) fn script_string_size(ctx: &mut Ctx<'_, '_, Usp10>, (StringHandle(string),): (StringHandle,)) -> Result<Reply, End> {
    inside(ctx, "ScriptString_pSize", string, 0)
}

/// ScriptString_pcOutChars: 文字の数の番地。
///
/// # 契約
/// - 拒む: [`inside`] の拒むもの
/// - 後: SSA_CLIP か SSA_FULLMEASURE なら幅に収まる文字の数、他は全ての文字の数の番地 @test(sake::guests uspstr::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, (StringHandle,)) -> Result<Reply, End>)]
pub(super) fn script_string_out_chars(ctx: &mut Ctx<'_, '_, Usp10>, (StringHandle(string),): (StringHandle,)) -> Result<Reply, End> {
    inside(ctx, "ScriptString_pcOutChars", string, CHARS_AT)
}

/// ScriptString_pLogAttr: 切れ目の並びの番地。
///
/// # 契約
/// - 拒む: [`inside`] の拒むもの
/// - 後: 文字ごとの SCRIPT_LOGATTR の番地。SSA_BREAK で求めていなければ 0 @test(sake::guests uspstr::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, (StringHandle,)) -> Result<Reply, End>)]
pub(super) fn script_string_log_attr(ctx: &mut Ctx<'_, '_, Usp10>, (StringHandle(string),): (StringHandle,)) -> Result<Reply, End> {
    inside(ctx, "ScriptString_pLogAttr", string, BREAKS_AT)
}
