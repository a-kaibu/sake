//! 切り詰めの「…」の印 (IDWriteFactory::CreateEllipsisTrimmingSign): 形式を写した、文字列「…」だけのレイアウトとして持つ。
//!
//! 決まりは Windows 実機 (guest/dwsign.golden) で測った:
//! - 寸法は「…」の送りで、高さと基線は 0。折り返せる条件はどちらも 0。
//! - 描画はレイアウトの描画と同じ呼び出しで、基線を渡された原点に置く。右から読む形式なら原点は字の右の端。
//! - 効果と向きの引数は使わない。形式を後で変えても印は変わらない。
//! - はみ出しは、字のインクの箱が、幅が寸法の幅で高さ 0 の箱から出る長さ。

#[cfg(test)]
mod tests;

use sake_font::design::Extent;
use sake_font::sysface::FontFile;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::cases::DwriteCase;
use crate::compose::{Composed, ELLIPSIS};
use crate::faces::calls::{broken, file_of};
use crate::simulate;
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

/// 原点に置いた字のインクの箱 (左・下・右・上。上向きが正)。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InkBox {
    /// 箱の四辺。
    pub bounds: [f32; 4],
}

/// インクの箱の並び `boxes` が、幅 `width` で高さ 0 の箱からはみ出す長さ (左・上・右・下)。箱が無ければ全て 0。
///
/// # 契約
/// - 後: どの箱も、はみ出した長さを足した箱に入る @test(tests::every_box_is_inside_the_overhang)
#[must_use]
pub fn overhang(boxes: &[InkBox], width: f32) -> [f32; 4] {
    let Some((first, rest)) = boxes.split_first() else { return [0.0; 4] };
    let [left, low, right, high] = rest.iter().fold(first.bounds, |[left, low, right, high], InkBox { bounds: [a, b, c, d] }| [left.min(*a), low.min(*b), right.max(*c), high.max(*d)]);
    [0.0 - left, high, right - width, 0.0 - low]
}

/// 組んだ印の字ごとのインクの箱。模した太字と斜体は書体の寸法と同じに広げる。
///
/// # 契約
/// - 拒む: 機械に無いか読めない書体のファイル
/// - 後: 送り幅の順に並ぶ字の、設計の箱に 大きさ / em の単位を掛けた箱 @test(sake::guests dwsign::the_default_host_matches_windows)
pub(crate) fn boxes(files: &[FontFile], composed: &Composed) -> Result<Vec<InkBox>, Halt> {
    let mut boxes = Vec::new();
    let mut pen = 0.0_f32;
    for piece in composed.pieces.iter().filter(|piece| !piece.drawn.is_empty()) {
        let (file, face) = file_of(files, piece.look)?;
        let [unit, ..] = piece.look.row.metrics;
        let scaled = |value: i16| f32::from(value) * piece.size / f32::from(unit);
        for drawn in &piece.drawn {
            let bounds = file.ink(face, drawn.glyph).ok_or_else(broken)?;
            // 模倣は箱だけを広げるので、送りと高さは 0 にして渡す。
            let [left, low, right, high] = simulate::extent(Extent { width: 0, bounds, height: 0, top: 0 }, piece.look.simulations(), unit).bounds;
            boxes.push(InkBox { bounds: [pen + scaled(left), scaled(low), pen + scaled(right), scaled(high)] });
            pen += drawn.advance;
        }
    }
    Ok(boxes)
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
