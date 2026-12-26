//! 幅の割り振り (ScriptJustify)。
//!
//! 答えは Windows 実機 (guest/uspmath.golden) で測った。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_usp10_core::justify::{Weight, justified, weight_of};

use super::Usp10;
use super::memory::{read_steps, read_units, write_steps};
use super::script::{E_INVALIDARG, S_OK};
use crate::usp10::cases::Usp10Case;

sake::word_args! {
    i32, u32::cast_signed;
    /// グリフの数。
    GlyphCount,
    /// 並び全体の幅の増減。
    WidthChange,
    /// カシダの最小の幅。
    KashidaWidth,
}

/// 実装している関数。
pub static APIS: [Api; 1] = [
    api!(Usp10, "ScriptJustify", script_justify),
];

/// ScriptJustify: グリフの進みを、並び全体の幅を変えるように割り振る。
///
/// # 契約
/// - 拒む: 読めない引数、測っていない SCRIPT_VISATTR ([`weight_of`])、書けない出力先なら `Unsupported`
/// - 後: NULL の引数と 1 より少ない数は E_INVALIDARG で最後のエラーを変えない。他は [`justified`] を書いて最後のエラーを 0 にし、S_OK (カシダの最小の幅は、字と空白だけの並びでは効かない) @test(sake::guests uspmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, (Va, Va, GlyphCount, WidthChange, KashidaWidth, Va)) -> Result<Reply, End>)]
fn script_justify(ctx: &mut Ctx<'_, '_, Usp10>, (visible, steps, GlyphCount(count), WidthChange(extra), _kashida, out): (Va, Va, GlyphCount, WidthChange, KashidaWidth, Va)) -> Result<Reply, End> {
    const API: &str = "ScriptJustify";
    if visible.get() == 0 || steps.get() == 0 || out.get() == 0 || count <= 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let visible = read_units(ctx, API, visible.get(), count.cast_unsigned())?;
    let weights = weights_of(API, &visible)?;
    let steps = read_steps(ctx, API, steps.get(), count.cast_unsigned())?;
    write_steps(ctx, API, out.get(), &justified(&weights, &steps, extra))?;
    ctx.fail(WinError::SUCCESS, S_OK)
}

/// SCRIPT_VISATTR の並び `visible` のグリフの扱い。
///
/// # 契約
/// - 拒む: [`weight_of`] の拒む語を含めば `Unsupported`
/// - 後: 語ごとの扱い @test(sake::guests uspmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (外なら断る)
#[flux_rs::spec(fn(&str, &[u16]) -> Result<Vec<Weight>, End>)]
pub(super) fn weights_of(api: &'static str, visible: &[u16]) -> Result<Vec<Weight>, End> {
    let mut weights = Vec::with_capacity(visible.len());
    for word in visible {
        weights.push(weight_of(*word).ok_or(unsupported(api, Usp10Case::OtherJustification))?);
    }
    Ok(weights)
}
