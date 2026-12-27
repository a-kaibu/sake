//! IDWriteTextLayout の、組んだ行の寸法と字の寸法を答える方法。

use sake_num::{Absent, OrAbsent as _};
use super::super::Dwrite;
use super::super::format::Choice;
use sake_dwrite_core::levels::depth;
use sake_dwrite_core::place::Across;
use super::super::layout::state::Layout;
use sake_dwrite_core::wrap::cluster_flags;
use super::super::measuring::{Asked, answer};
use super::super::drawing::painted_layout;
use super::super::textlayout::layout_at;
use super::super::text::{given, measured};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::{ComObject, DataLength};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use super::{E_NOT_SUFFICIENT_BUFFER, Placed, Composed, composed};

/// レイアウト `this` の寸法を `words` で書く。`total` は項目の数の出力先 (数を書かない関数では `None`)。
///
/// # 契約
/// - 拒む: レイアウトでないポインタか [`composed`] の `End`。書けない出力先は access violation
/// - 後: 向きの食い違いは数を 0 にして、他は何も書かずにその失敗 @test(sake::guests dwjustcl::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, (u32, Option<Va>), _) -> Result<Reply, End>)]
fn answered_with(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, (this, total): (u32, Option<Va>), words: impl FnOnce(&mut Ctx<'_, '_, Dwrite>, Composed) -> Result<Reply, End>) -> Result<Reply, End> {
    let layout = layout_at(ctx, api, this)?.clone();
    match composed(ctx, api, &layout)? {
        Ok(composed) => words(ctx, composed),
        Err(failed) => match total.map(|total| given(ctx, total, &[0])).transpose()? {
            Some(Reply::Return(S_OK)) | None => Ok(Reply::Return(failed)),
            Some(reply) => Ok(reply),
        },
    }
}

/// 読む向きと行の進む向きが食い違うか。
pub(crate) const fn conflicts(layout: &Layout) -> bool {
    let choices = &layout.format.choices;
    (choices.get(Choice::Reading) >= 2) != (choices.get(Choice::Flow) >= 2)
}

/// 全体の寸法 (DWRITE_TEXT_METRICS) の 9 語。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`
/// - 後: 左・上・幅・後ろの空白も含む幅・高さ・箱の幅と高さ・文字の向きの深さ ([`depth`]。左から読むなら 1)・行の数 @test(sake::guests dwlines::the_default_host_matches_windows) @test(sake::guests dwturn::the_default_host_matches_windows)
fn whole_words(ctx: &Ctx<'_, '_, Dwrite>, api: &'static str, this: u32, composed: &Composed) -> Result<[u32; 9], End> {
    let layout = layout_at(ctx, api, this)?;
    let Across { left, width, whole } = composed.bounds();
    let [side, tall] = layout.sides;
    let depth = depth(&composed.turned, &composed.counts());
    let [left, top, width, whole, height] = [left, composed.top, width, whole, composed.height()].map(f32::to_bits);
    Ok([left, top, width, whole, height, side, tall, depth, measured(composed.lines.len())?])
}

/// IDWriteTextLayout::GetMetrics。
///
/// # 契約
/// - 拒む: [`answered_with`] の拒むもの
/// - 後: 全体の寸法を書いて S_OK @test(sake::guests dwlines::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va)) -> Result<Reply, End>)]
pub(crate) fn get_layout_metrics(ctx: &mut Ctx<'_, '_, Dwrite>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    answer(ctx, Asked::Metrics { this: this.0, out: out.get() })
}

/// IDWriteTextLayout2::GetMetrics。
///
/// # 契約
/// - 拒む: [`answered_with`] の拒むもの
/// - 後: 全体の寸法と、後ろの空白も含む高さ (高さと同じ) を書いて S_OK @test(sake::guests dwspacing::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va)) -> Result<Reply, End>)]
pub(crate) fn get_layout_metrics_1(ctx: &mut Ctx<'_, '_, Dwrite>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    answer(ctx, Asked::Metrics1 { this: this.0, out: out.get() })
}

/// 項目ごとの語の並び `items` を、`room` 個の入れ物 `out` へ写す。`total` は項目の数の出力先。
///
/// # 契約
/// - 拒む: 書けない出力先は access violation
/// - 後: 数を書き、入れ物が足りれば全てを写して S_OK、足りなければ何も写さずに E_NOT_SUFFICIENT_BUFFER @test(sake::guests dwlayobj::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &[Vec<u32>], (Va, u32, Va)) -> Result<Reply, End>)]
fn listed(ctx: &mut Ctx<'_, '_, Dwrite>, items: &[Vec<u32>], (out, room, total): (Va, u32, Va)) -> Result<Reply, End> {
    let count = measured(items.len())?;
    let counted = given(ctx, total, &[count])?;
    if count == 0 || !matches!(counted, Reply::Return(S_OK)) {
        return Ok(counted);
    }
    if room < count {
        return Ok(Reply::Return(E_NOT_SUFFICIENT_BUFFER));
    }
    given(ctx, out, &items.concat())
}

/// 行の寸法の語 (DWRITE_LINE_METRICS か、余りの置き方も持つ DWRITE_LINE_METRICS1)。
///
/// # 契約
/// - 後: 長さ・後ろの空白・改行・高さ・基線・切り詰めたかの 6 語。`more` なら行の前と後ろの余りも @test(sake::guests dwlines::the_default_host_matches_windows) @test(sake::guests dwspacing::the_default_host_matches_windows)
fn line_words(composed: &Composed, more: bool) -> Vec<Vec<u32>> {
    let words = |Placed { line, row, trimmed, .. }: &Placed| {
        let mut words = vec![line.length, line.trailing, line.newline, row.height.to_bits(), row.baseline.to_bits(), u32::from(*trimmed)];
        if more {
            words.extend([row.before.to_bits(), row.after.to_bits()]);
        }
        words
    };
    composed.lines.iter().map(words).collect()
}

/// IDWriteTextLayout::GetLineMetrics。
///
/// # 契約
/// - 拒む: [`answered_with`] の拒むもの
/// - 後: 行ごとの 6 語の、[`listed`] の答え @test(sake::guests dwlines::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va, DataLength, Va)) -> Result<Reply, End>)]
pub(crate) fn get_line_metrics(ctx: &mut Ctx<'_, '_, Dwrite>, (this, out, room, total): (ComObject, Va, DataLength, Va)) -> Result<Reply, End> {
    answer(ctx, Asked::Lines { this: this.0, out: out.get(), room: room.0, total: total.get(), more: false })
}

/// IDWriteTextLayout3::GetLineMetrics。
///
/// # 契約
/// - 拒む: [`answered_with`] の拒むもの
/// - 後: 行ごとの 8 語の、[`listed`] の答え @test(sake::guests dwspacing::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va, DataLength, Va)) -> Result<Reply, End>)]
pub(crate) fn get_line_metrics_1(ctx: &mut Ctx<'_, '_, Dwrite>, (this, out, room, total): (ComObject, Va, DataLength, Va)) -> Result<Reply, End> {
    answer(ctx, Asked::Lines { this: this.0, out: out.get(), room: room.0, total: total.get(), more: true })
}

/// IDWriteTextLayout::GetClusterMetrics。
///
/// # 契約
/// - 拒む: [`answered_with`] の拒むもの
/// - 後: まとまりごとの幅と長さと印の、[`listed`] の答え @test(sake::guests dwlines::the_default_host_matches_windows) @test(sake::guests dwjustcl::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va, DataLength, Va)) -> Result<Reply, End>)]
pub(crate) fn get_cluster_metrics(ctx: &mut Ctx<'_, '_, Dwrite>, (this, out, room, total): (ComObject, Va, DataLength, Va)) -> Result<Reply, End> {
    answer(ctx, Asked::Clusters { this: this.0, out: out.get(), room: room.0, total: total.get() })
}

/// 測り終えた (測るもののない) レイアウトの、頼まれた寸法を書く。
///
/// # 契約
/// - 拒む: [`answered_with`] の拒むもの
/// - 後: 全体の寸法、行ごとの寸法、まとまりごとの寸法を [`listed`] で書く @test(sake::guests dwlines::the_default_host_matches_windows) @test(sake::guests dwspacing::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, Asked) -> Result<Reply, End>)]
pub(crate) fn measured_answer(ctx: &mut Ctx<'_, '_, Dwrite>, asked: Asked) -> Result<Reply, End> {
    match asked {
        Asked::Metrics { this, out } => {
            const API: &str = "IDWriteTextLayout::GetMetrics";
            answered_with(ctx, API, (this, None), |ctx, composed| {
                let words = whole_words(ctx, API, this, &composed)?;
                given(ctx, Va::new(out), &words)
            })
        }
        Asked::Metrics1 { this, out } => {
            const API: &str = "IDWriteTextLayout2::GetMetrics";
            answered_with(ctx, API, (this, None), |ctx, composed| {
                let mut words = whole_words(ctx, API, this, &composed)?.to_vec();
                words.push(composed.height().to_bits());
                given(ctx, Va::new(out), &words)
            })
        }
        Asked::Lines { this, out, room, total, more } => {
            let api = if more { "IDWriteTextLayout3::GetLineMetrics" } else { "IDWriteTextLayout::GetLineMetrics" };
            answered_with(ctx, api, (this, Some(Va::new(total))), |ctx, composed| listed(ctx, &line_words(&composed, more), (Va::new(out), room, Va::new(total))))
        }
        Asked::Clusters { this, out, room, total } => {
            const API: &str = "IDWriteTextLayout::GetClusterMetrics";
            answered_with(ctx, API, (this, Some(Va::new(total))), |ctx, composed| {
                let mut items: Vec<Vec<u32>> = Vec::with_capacity(composed.pieces.len());
                for (index, piece) in composed.pieces.iter().enumerate() {
                    let turned = composed.turned.get(index).copied().absent_default(Absent::PastEnd);
                    items.push(vec![piece.cluster.width.to_bits(), cluster_flags(piece.cluster, turned)]);
                }
                listed(ctx, &items, (Va::new(out), room, Va::new(total)))
            })
        }
        Asked::Draw { this, context, renderer, origin } => painted_layout(ctx, this, context, renderer, origin),
    }
}
