//! 出力への写しと、定数を使う計算の並び順。
use super::*;

/// 出力のレジスタと、書く成分のうち一番小さいもの。
///
/// # 契約
/// - 拒む: 出力のレジスタへ書かなければ `None`
/// - 後: 出力のレジスタと一番小さい成分 @test(sake::guests d3dcfold::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Inst) -> Option<(u32, u8)>)]
fn landing(own: &Inst) -> Option<(u32, u8)> {
    let out = own.only()?;
    let Target::Output(register) = out.target else { return None };
    Some((register, out.lanes.iter().map(|&(to, _)| to).min()?))
}

/// `later` が入力の写しで、`former` が定数を使って同じ出力の後ろの成分を書くか。
///
/// # 契約
/// - 後: 写しを先に置く並びなら真 @test(sake::guests d3dcfold::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Inst, &Inst) -> bool)]
fn ahead(former: &Inst, later: &Inst) -> bool {
    let moved = later.op == Op::MOV && !later.saturate && later.sources.iter().flatten().all(|cell| matches!(cell.base, Base::Input(..)));
    let literal = former.op != Op::MOV && former.sources.iter().flatten().any(|cell| matches!(cell.base, Base::Word(_)));
    moved && literal && matches!((landing(former), landing(later)), (Some(first), Some(second)) if first.0 == second.0 && second.1 < first.1)
}

/// 定数を使う計算の後に、同じ出力の前の成分への入力の写しがあれば、写しを先にする (Windows の並び)。
///
/// # 契約
/// - 後: 入力の写しは、定数を使って後ろの成分を書く計算より先 @test(sake::guests d3dcfold::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Vec<Step>) -> ())]
pub(in crate::lower) fn copies_first(steps: &mut Vec<Step>) {
    lists(steps, &mut |own| {
        for at in 1..own.len() {
            let former = at.checked_sub(1).and_then(|before| own.get(before));
            let turn = matches!((former, own.get(at)), (Some(Step::Do(former)), Some(Step::Do(later))) if ahead(former, later));
            if turn && let Some(pair) = at.checked_sub(1).and_then(|before| own.get_mut(before..=at)) {
                pair.reverse();
            }
        }
    });
}
