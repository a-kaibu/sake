//! 左右を入れ替えても同じ命令の、引数の並び。

use sake_num::{Absent, OrAbsent as _, host_len};

use crate::lower::allocate::Seats;
use crate::lower::clean::lists;
use crate::lower::code::{Base, Cell, Inst, Op, Step};

/// 元の種類と、その中の番号。
type Rank = (u8, usize, u32);

/// 左右を並べ直す命令か。
///
/// # 契約
/// - 後: 左右を並べ直す命令なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(Op) -> bool)]
const fn sorted(op: Op) -> bool {
    op.swaps() && !matches!(op, Op::MAD | Op::IMAD) || matches!(op, Op::EQ | Op::NE | Op::IEQ | Op::INE | Op::IMIN | Op::IMAX | Op::UMIN | Op::UMAX)
}

/// 左右が逆なだけの成分どうしを、同じ読み方にする。
///
/// # 契約
/// - 後: 左右が逆なだけの成分どうしを、同じ読み方にする @test(sake::guests d3dcompile::the_default_host_matches_windows)
/// - 変える: own.sources
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&mut Inst) -> ())]
fn alternate(own: &mut Inst) {
    let Some((mut left, mut right)) = own.sources.first().cloned().zip(own.sources.get(1).cloned()) else { return };
    if own.sources.len() != 2 {
        return;
    }
    for at in 1..left.len() {
        let pair = (left.get(at).copied(), right.get(at).copied());
        let turned = (0..at).any(|from| (right.get(from).copied(), left.get(from).copied()) == pair);
        if turned && let (Some(one), Some(two)) = (left.get_mut(at), right.get_mut(at)) {
            core::mem::swap(one, two);
        }
    }
    own.sources = vec![left, right];
}

/// 引数を、元の並びにする。`blocks` は `cbuffer` の宣言の順。同じレジスタを読むなら、書かれた順の逆になる。
///
/// # 契約
/// - 後: 引数を、元の並びにする。`blocks` は `cbuffer` の宣言の順。同じレジスタを読むなら、書かれた順の逆になる @test(sake::guests d3dcompile::the_default_host_matches_windows)
/// - 変える: steps
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
// Flux の内部エラーでこの関数の中身は読めないので、署名だけを与える。
#[flux_rs::trusted]
#[flux_rs::spec(fn(&mut Vec<Step>, &Seats, &[usize]) -> ())]
pub(super) fn arrange(steps: &mut Vec<Step>, seats: &Seats, blocks: &[usize]) {
    let rank = |cell: &Cell| -> Rank {
        match cell.base {
            Base::Lane(value, lane) => (0, 0, seats.get(&(value, lane)).map(|own| own.0).absent(Absent::NotFound, 0)),
            Base::Input(register, _) => (1, host_len(register), 0),
            Base::Special(kind) => (2, 0, kind),
            Base::Constant(block, slot, _, _) => (3, blocks.iter().position(|own| *own == block).absent(Absent::NotFound, 0), slot),
            Base::Table(slot, _, _) => (4, 0, slot),
            Base::Thing(..) | Base::Word(_) | Base::Unset(_) | Base::Lost => (5, 0, 0),
        }
    };
    lists(steps, &mut |own| {
        for step in own {
            let Step::Do(own) = step else { continue };
            if sorted(own.op)
                && own.array.is_none()
                && let [left, right] = own.sources.as_mut_slice()
                && let (Some(first), Some(second)) = (left.first(), right.first())
                && !(own.op == Op::NE && first.as_word().is_some())
                && rank(first) >= rank(second)
                && left != right
            {
                core::mem::swap(left, right);
            }
            let level = |own: &Inst| matches!(own.sources.as_slice(), [left, right] if left.first().zip(right.first()).is_some_and(|(one, two)| one.mates(*two)));
            if sorted(own.op) && own.array.is_none() && level(own) {
                alternate(own);
            }
        }
    });
}
