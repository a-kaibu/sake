//! 組んだ行の寸法と字の寸法を、ゲストへ書く。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Step};

use super::types::{Asked, Measurer, Then, Want};
use super::{layout_of, refused};
use crate::cases::DwriteCase;
use crate::compose::{Composed, Placed, composed};
use crate::levels::depth;
use crate::place::Across;
use crate::typeset::narrow;
use crate::wrap::cluster_flags;

/// 入れ物の足りない失敗 (HRESULT_FROM_WIN32(ERROR_INSUFFICIENT_BUFFER))。
const E_NOT_SUFFICIENT_BUFFER: u32 = 0x8007_007A;

fn put(measurer: &mut Measurer<'_>, at: u32, words: &[u32]) -> Result<(), Halt> {
    measurer.guest.write(Va::new(at), &words.iter().flat_map(|word| word.to_le_bytes()).collect::<Vec<u8>>())
}

/// 項目ごとの語の並び `items` を、`room` 個の入れ物 `out` へ写す。`total` は項目の数の出力先。
///
/// # 契約
/// - 拒む: 書けない出力先は access violation
/// - 後: 数を書き、入れ物が足りれば全てを写して S_OK、足りなければ何も写さずに E_NOT_SUFFICIENT_BUFFER @test(sake::guests dwlayobj::the_default_host_matches_windows)
fn listed(measurer: &mut Measurer<'_>, items: &[Vec<u32>], (out, room, total): (u32, u32, u32)) -> Result<u32, Halt> {
    let count = narrow(items.len())?;
    put(measurer, total, &[count])?;
    if count == 0 {
        return Ok(0);
    }
    if room < count {
        return Ok(E_NOT_SUFFICIENT_BUFFER);
    }
    put(measurer, out, &items.concat())?;
    Ok(0)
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

/// 全体の寸法 (DWRITE_TEXT_METRICS) の 9 語。
///
/// # 契約
/// - 後: 左・上・幅・後ろの空白も含む幅・高さ・箱の幅と高さ・文字の向きの深さ ([`depth`]。左から読むなら 1)・行の数 @test(sake::guests dwlines::the_default_host_matches_windows) @test(sake::guests dwturn::the_default_host_matches_windows)
fn whole_words(sides: [u32; 2], composed: &Composed) -> Result<[u32; 9], Halt> {
    let Across { left, width, whole } = composed.bounds();
    let [side, tall] = sides;
    let depth = depth(&composed.turned, &composed.counts());
    let [left, top, width, whole, height] = [left, composed.top, width, whole, composed.height()].map(f32::to_bits);
    Ok([left, top, width, whole, height, side, tall, depth, narrow(composed.lines.len())?])
}

/// 測り終えたレイアウトの、頼まれた寸法を書く。
///
/// # 契約
/// - 拒む: レイアウトでないポインタか [`composed`] の拒むもの。書けない出力先は access violation
/// - 後: 向きの食い違いは数を 0 にして、他は何も書かずにその失敗。他は全体の寸法、行ごとの寸法、まとまりごとの寸法を書く @test(tests::conflicting_directions_count_nothing) @test(sake::guests dwlines::the_default_host_matches_windows) @test(sake::guests dwspacing::the_default_host_matches_windows) @test(sake::guests dwjustcl::the_default_host_matches_windows)
pub(super) fn written(measurer: &mut Measurer<'_>, asked: Asked) -> Result<Step<Want, Then>, Halt> {
    let layout = layout_of(measurer.table, asked.this())?.clone();
    let composed = match composed(&measurer.setting(), &layout)? {
        Ok(composed) => composed,
        Err(failed) => {
            if let Asked::Lines { total, .. } | Asked::Clusters { total, .. } = asked {
                put(measurer, total, &[0])?;
            }
            return Ok(Step::Done(Answer::new(failed)));
        }
    };
    let result = match asked {
        Asked::Metrics { out, .. } => {
            put(measurer, out, &whole_words(layout.sides, &composed)?)?;
            0
        }
        Asked::Metrics1 { out, .. } => {
            let mut words = whole_words(layout.sides, &composed)?.to_vec();
            words.push(composed.height().to_bits());
            put(measurer, out, &words)?;
            0
        }
        Asked::Lines { out, room, total, more, .. } => listed(measurer, &line_words(&composed, more), (out, room, total))?,
        Asked::Clusters { out, room, total, .. } => {
            let mut items: Vec<Vec<u32>> = Vec::with_capacity(composed.pieces.len());
            for (index, piece) in composed.pieces.iter().enumerate() {
                let turned = composed.turned.get(index).copied().absent_default(Absent::PastEnd);
                items.push(vec![piece.cluster.width.to_bits(), cluster_flags(piece.cluster, turned)]);
            }
            listed(measurer, &items, (out, room, total))?
        }
        Asked::Draw { .. } => return Err(refused(DwriteCase::Unmeasured)),
    };
    Ok(Step::Done(Answer::new(result)))
}
