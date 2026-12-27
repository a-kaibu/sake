//! 定数の畳み込み。
use super::*;

/// 小数の `+ - * /`。
///
/// # 契約
/// - 後: 小数の `+ - * /` @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(Op, Cell, Cell) -> Eased)]
pub(super) fn arithmetic(op: Op, own: Cell, other: Cell) -> Eased {
    let (left, right) = (own.as_real(), other.as_real());
    let truth = |value: bool| Eased::Done(Cell::word(mask(value)));
    let both = own.negative && other.negative;
    match op {
        Op::MUL if left.is_some_and(f32::is_nan) => Eased::Done(own),
        Op::MUL if right.is_some_and(f32::is_nan) => Eased::Done(other),
        Op::LT | Op::NE if own == other => truth(false),
        Op::GE | Op::EQ if own == other => truth(true),
        Op::LT | Op::GE if own.absolute && !own.negative && right == Some(0.0) => truth(op == Op::GE),
        Op::LT | Op::GE if both => Eased::Turn(op, vec![other.negate(), own.negate()]),
        Op::MIN | Op::MAX if own == other => Eased::Done(own),
        Op::MAX if own.negate() == other && !own.absolute => Eased::Done(own.positive()),
        Op::MUL if both => Eased::Turn(op, vec![own.negate(), other.negate()]),
        Op::DIV if own == other => Eased::Done(Cell::real(1.0)),
        Op::DIV if left == Some(0.0) => Eased::Done(Cell::word(0)),
        Op::ADD if left == Some(0.0) => Eased::Done(other),
        Op::ADD if right == Some(0.0) => Eased::Done(own),
        Op::MUL if left == Some(0.0) || right == Some(0.0) => Eased::Done(Cell::word(0)),
        Op::MUL if left == Some(1.0) => Eased::Done(other),
        Op::MUL if right == Some(1.0) => Eased::Done(own),
        Op::MUL if left == Some(-1.0) => Eased::Done(other.negate()),
        Op::MUL if right == Some(-1.0) => Eased::Done(own.negate()),
        Op::MUL if left == Some(2.0) => Eased::Turn(Op::ADD, vec![other, other]),
        Op::MUL if right == Some(2.0) => Eased::Turn(Op::ADD, vec![own, own]),
        Op::DIV => match right.map(f32::recip).filter(|over| over.is_normal()) {
            Some(over) => Eased::Turn(Op::MUL, vec![own, Cell::real(over)]),
            None => Eased::Kept,
        },
        _ => Eased::Kept,
    }
}

/// 整数の演算。
///
/// # 契約
/// - 後: 整数の演算 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(Op, Cell, Cell) -> Eased)]
pub(super) fn whole(op: Op, own: Cell, other: Cell) -> Eased {
    let (left, right) = (own.as_word(), other.as_word());
    let done = |zero: Option<u32>, kept: Cell| if zero == Some(0) { Eased::Done(kept) } else { Eased::Kept };
    let truth = |value: bool| Eased::Done(Cell::word(mask(value)));
    match op {
        Op::ILT | Op::ULT | Op::INE if own == other => truth(false),
        Op::IGE | Op::UGE | Op::IEQ if own == other => truth(true),
        Op::ULT if right == Some(0) => truth(false),
        Op::UGE if right == Some(0) => truth(true),
        Op::XOR if own == other => Eased::Done(Cell::word(0)),
        Op::OR if own == other || right == Some(u32::MAX) => Eased::Done(other),
        Op::IADD if left == Some(0) && other.negative => Eased::Turn(Op::INEG, vec![other.minus()]),
        Op::IADD if right == Some(0) && own.negative => Eased::Turn(Op::INEG, vec![own.minus()]),
        Op::ISHL | Op::ISHR | Op::USHR if right.is_some_and(|by| by.trailing_zeros() >= 5) => Eased::Done(own),
        Op::IADD if own == other => Eased::Turn(Op::ISHL, vec![own, Cell::word(1)]),
        Op::IMUL if right == Some(u32::MAX) => Eased::Turn(Op::INEG, vec![own]),
        Op::IADD | Op::OR | Op::XOR if left == Some(0) && other.bare() => Eased::Done(other),
        Op::IADD | Op::OR | Op::XOR | Op::ISHL | Op::ISHR | Op::USHR => done(right, own),
        Op::IMUL | Op::AND if left == Some(0) || right == Some(0) => Eased::Done(Cell::word(0)),
        Op::AND if left == Some(u32::MAX) || own == other => Eased::Done(other),
        Op::AND if right == Some(u32::MAX) => Eased::Done(own),
        Op::IMUL if left == Some(1) => Eased::Done(other),
        Op::IMUL if right == Some(1) => Eased::Done(own),
        Op::IMUL => match (left.and_then(power), right.and_then(power)) {
            (_, Some(shift)) => Eased::Turn(Op::ISHL, vec![own, Cell::word(shift)]),
            (Some(shift), None) => Eased::Turn(Op::ISHL, vec![other, Cell::word(shift)]),
            (None, None) => Eased::Kept,
        },
        _ => Eased::Kept,
    }
}

/// 小数の答えのビットを変えずに軽くした形。
///
/// # 契約
/// - 後: 小数の答えのビットを変えずに軽くした形 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(Op, &[Cell]) -> Eased)]
pub(super) fn same(op: Op, all: &[Cell]) -> Eased {
    let &[own, other] = all else { return Eased::Kept };
    let (left, right) = (own.as_real(), other.as_real());
    match op {
        Op::ADD if left == Some(0.0) => Eased::Done(other),
        Op::ADD if right == Some(0.0) => Eased::Done(own),
        Op::MUL if left == Some(1.0) => Eased::Done(other),
        Op::MUL | Op::DIV if right == Some(1.0) => Eased::Done(own),
        Op::MUL if own.negative && other.negative => Eased::Turn(op, vec![own.negate(), other.negate()]),
        _ => Eased::Kept,
    }
}

/// 引数 `all` の演算 `op` を軽くした形。`masked` は、最初の引数が 0 か全部 1 か。`exact` なら、小数の答えのビットを変えない形だけにする。
///
/// # 契約
/// - 後: 引数 `all` の演算 `op` を軽くした形。`masked` は、最初の引数が 0 か全部 1 か。`exact` なら、小数の答えのビットを変えない形だけにする @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(Op, &[Cell], bool, bool) -> Eased)]
pub(in crate::lower) fn ease(op: Op, all: &[Cell], masked: bool, exact: bool) -> Eased {
    let words: Option<Vec<u32>> = all.iter().map(|cell| cell.as_word()).collect();
    if let Some(value) = words.and_then(|words| known(op, &words)) {
        return Eased::Done(Cell::word(value));
    }
    if exact {
        return same(op, all);
    }
    match *all {
        [own] if op == Op::LOG && own.negative && own.absolute => Eased::Done(Cell::real(f32::NEG_INFINITY)),
        [own, other] => match arithmetic(op, own, other) {
            Eased::Kept => whole(op, own, other),
            eased @ (Eased::Done(_) | Eased::Turn(..)) => eased,
        },
        [test, then, other] if op == Op::MOVC => chosen(test, then, other, masked),
        [own, other, last] if op == Op::MAD => {
            if last.as_real() == Some(0.0) {
                return Eased::Turn(Op::MUL, vec![own, other]);
            }
            match arithmetic(Op::MUL, own, other) {
                Eased::Done(part) => Eased::Turn(Op::ADD, vec![part, last]),
                Eased::Turn(..) | Eased::Kept => Eased::Kept,
            }
        }
        _ => Eased::Kept,
    }
}
