//! Guest SSA の演算の Wasm の命令と、値が使う値 (最適化の段と、ビルドのときに作る遅延したフラグの式
//! ([`crate::flags`]) で同じもの。build.rs も `#[path]` でこのファイルを使う)。

use sake_num::{Absent, OrAbsent as _};
use sake_ssa::ir::{Bin, Lanes, Node, Value};
use wasm_encoder::Instruction;

/// 値が使う値。
pub(crate) fn operands<W: Copy, I: Copy, V: Lanes>(node: Node<W, I, V>) -> [Option<Value>; 3] {
    match node {
        Node::Bin(_, a, b) => [Some(a), Some(b), None],
        Node::Un(_, a) => [Some(a), None, None],
        Node::Select(c, a, b) | Node::Wide(_, c, a, b) => [Some(c), Some(a), Some(b)],
        Node::Packed(op) => op.operands(),
        Node::Const(_) | Node::Input(_) | Node::Load(_) => [None, None, None],
    }
}


/// 演算 `op` の Wasm の命令の列。引数は一つずつ `widen` で広げてから積む。
pub(crate) const fn bin(op: Bin) -> &'static [Instruction<'static>] {
    match op {
        Bin::Add => &[Instruction::I32Add],
        Bin::Sub => &[Instruction::I32Sub],
        Bin::And => &[Instruction::I32And],
        Bin::Or => &[Instruction::I32Or],
        Bin::Xor => &[Instruction::I32Xor],
        // Wasm のシフトも量の下位 5 ビットだけを使う。
        Bin::Shl => &[Instruction::I32Shl],
        Bin::Shr => &[Instruction::I32ShrU],
        Bin::Sar => &[Instruction::I32ShrS],
        Bin::Eq => &[Instruction::I32Eq],
        Bin::Ult => &[Instruction::I32LtU],
        Bin::Slt => &[Instruction::I32LtS],
        Bin::Mul => &[Instruction::I32Mul],
        Bin::MulHigh => &[Instruction::I64Mul, Instruction::I64Const(32), Instruction::I64ShrS, Instruction::I32WrapI64],
        Bin::MulHighU => &[Instruction::I64Mul, Instruction::I64Const(32), Instruction::I64ShrU, Instruction::I32WrapI64],
    }
}


/// 演算 `op` の引数を積んだ直後に置く命令 (上位の積は i64 へ符号拡張する)。
pub(crate) const fn widen(op: Bin) -> &'static [Instruction<'static>] {
    match op {
        Bin::MulHigh => &[Instruction::I64ExtendI32S],
        Bin::MulHighU => &[Instruction::I64ExtendI32U],
        Bin::Add | Bin::Sub | Bin::And | Bin::Or | Bin::Xor | Bin::Shl | Bin::Shr | Bin::Sar | Bin::Eq | Bin::Ult | Bin::Slt | Bin::Mul => &[],
    }
}

/// 値 `result` から辿れて二度以上使う、定数でも入口の値でもない値に 0 から順に番号を振った置き方 (式を Wasm にするときに、
/// その値は局所変数に置き、他は使う所で式のまま書く)。
///
/// # 契約
/// - 拒む: 値の番号が `nodes` の外を指せば None
/// - 後: 値ごとの置き方 (辿れない値も `None`) @test(every_lazy_formula_fits_the_flags_locals)
pub(crate) fn placement<W: Copy, I: Copy, V: Lanes>(nodes: &[Node<W, I, V>], result: Value) -> Option<Vec<Option<u32>>> {
    let mut uses = vec![0u32; nodes.len()];
    let mut reached = vec![false; nodes.len()];
    let mut stack = vec![result];
    *uses.get_mut(result.index())? = 1;
    while let Some(value) = stack.pop() {
        let seen = reached.get_mut(value.index())?;
        if *seen {
            continue;
        }
        *seen = true;
        for operand in operands(*nodes.get(value.index())?).into_iter().flatten() {
            let count = uses.get_mut(operand.index())?;
            *count = count.saturating_add(1);
            stack.push(operand);
        }
    }
    let mut next = 0u32;
    let mut slots = vec![None; nodes.len()];
    for (at, node) in nodes.iter().enumerate() {
        let computed = matches!(node, Node::Bin(..) | Node::Un(..) | Node::Select(..));
        if computed && reached.get(at).copied().absent(Absent::PastEnd, false) && uses.get(at).copied().absent(Absent::PastEnd, 0) > 1 {
            *slots.get_mut(at)? = Some(next);
            next = next.saturating_add(1);
        }
    }
    Some(slots)
}

/// 64 ビットの演算 `op` の Wasm の命令。引数は二つとも i64 で、比較は i32 を、他は i64 を積む。
///
/// # 契約
/// - 拒む: 上位の積なら `None` (一つの命令では書けない)
/// - 後: 演算の命令 (シフトの量は下位 6 ビット)
pub(crate) const fn wide_bin(op: Bin) -> Option<Instruction<'static>> {
    match op {
        Bin::Add => Some(Instruction::I64Add),
        Bin::Sub => Some(Instruction::I64Sub),
        Bin::And => Some(Instruction::I64And),
        Bin::Or => Some(Instruction::I64Or),
        Bin::Xor => Some(Instruction::I64Xor),
        Bin::Shl => Some(Instruction::I64Shl),
        Bin::Shr => Some(Instruction::I64ShrU),
        Bin::Sar => Some(Instruction::I64ShrS),
        Bin::Mul => Some(Instruction::I64Mul),
        Bin::Eq => Some(Instruction::I64Eq),
        Bin::Ult => Some(Instruction::I64LtU),
        Bin::Slt => Some(Instruction::I64LtS),
        Bin::MulHigh | Bin::MulHighU => None,
    }
}
