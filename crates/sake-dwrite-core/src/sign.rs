//! 切り詰めの「…」の印 (IDWriteFactory::CreateEllipsisTrimmingSign): 形式を写した、文字列「…」だけのレイアウトとして持つ。
//!
//! 決まりは Windows 実機 (guest/dwsign.golden) で測った:
//! - 寸法は「…」の送りで、高さと基線は 0。折り返せる条件はどちらも 0。
//! - 描画はレイアウトの描画と同じ呼び出しで、基線を渡された原点に置く。右から読む形式なら原点は字の右の端。
//! - 効果と向きの引数は使わない。形式を後で変えても印は変わらない。
//! - はみ出しは、字のインクの箱が、幅が寸法の幅で高さ 0 の箱から出る長さ ([`crate::over`])。

#[cfg(test)]
mod tests;

use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::cases::DwriteCase;
use crate::compose::{Composed, ELLIPSIS};
use crate::format::{Choice, Format, Trimming};
use crate::layout::state::Layout;
use crate::measuring::Measurer;

/// DWRITE_WORD_WRAPPING_NO_WRAP。
const NO_WRAP: u32 = 1;

/// 印のオブジェクトの表。
pub trait Signs {
    /// ポインタ `this` の印の持つレイアウト。
    fn sign(&self, this: ComObject) -> Option<&Layout>;
}

/// 工場 `factory` と形式 `format` の印の持つレイアウト。揃え・折り返し・切り詰めは形式に依らず、箱の幅と高さに限りを置かない。
///
/// # 契約
/// - 後: 文字列は「…」、読む向きは形式のまま @test(tests::a_sign_keeps_the_reading_direction_only) @test(sake::guests dwsign::the_default_host_matches_windows)
#[must_use]
pub fn sign_layout(factory: u32, format: &Format) -> Option<Layout> {
    let mut format = format.clone();
    format.choices.set(Choice::Text, 0);
    format.choices.set(Choice::Paragraph, 0);
    format.choices.set(Choice::Wrapping, NO_WRAP);
    format.trimming = Trimming::default();
    format.sign = 0;
    Layout::new((factory, format), vec![ELLIPSIS], [f32::MAX.to_bits(); 2], None)
}

/// 組んだ印の、行の左の端と基線を原点に置き直したもの。
///
/// # 契約
/// - 後: 上の端・基線・左の端は 0 で、他は変えない @test(tests::a_flattened_sign_starts_at_the_origin) @test(sake::guests dwsign::the_default_host_matches_windows)
#[must_use]
pub fn flattened(mut composed: Composed) -> Composed {
    composed.top = 0.0;
    for placed in &mut composed.lines {
        placed.row.baseline = 0.0;
        placed.across.left = 0.0;
    }
    composed
}

/// IDWriteInlineObject::GetBreakConditions。
///
/// # Errors
/// 印でないポインタと書けない出力先。
///
/// # 契約
/// - 後: 前と後ろの条件に 0 (DWRITE_BREAK_CONDITION_NEUTRAL) を書いて S_OK @test(crate::measuring::tests::only_a_sign_has_break_conditions) @test(sake::guests dwsign::the_default_host_matches_windows)
pub fn get_break_conditions(mut measurer: Measurer<'_>, (this, before, after): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    if measurer.table.sign(this).is_none() {
        return Err(Halt::Refused(DwriteCase::NotObject.into()));
    }
    measurer.guest.write(before, &[0; 4])?;
    measurer.guest.write(after, &[0; 4])?;
    Ok(Answer::new(0))
}
