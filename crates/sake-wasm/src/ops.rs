//! Guest SSA の演算の Wasm の命令と、値が使う値 (最適化の段と、ビルドのときに作る遅延したフラグの式
//! ([`crate::flags`]) で同じもの。build.rs も `#[path]` でこのファイルを使う)。

use sake_ssa::ir::{Bin, Lanes, Node, Value};
use wasm_encoder::Instruction;

/// 値が使う値。
///
/// # 契約
/// - 後: 値 `node` が使う値 (二項演算は二つ、単項演算は一つ、選ぶ値と割り算は三つ、128 ビットの演算はその使う値、他は無し)
///
/// 篩型で絞らない: 値はどれでも (使う値を並べるだけ)
#[flux_rs::spec(fn<W, I, V>(Node<W, I, V>) -> [Option<Value>; 3])]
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
///
/// # 契約
/// - 後: 引数を積んだ後に置く、演算 `op` の Wasm の命令の列 (シフトの量は下位 5 ビット、比較は 0 か 1。上位の積は i64 に符号拡張した引数の積の上位 32 ビット)
///
/// 篩型で絞らない: 命令の列はどの長さでも (演算ごとに決まる)
#[flux_rs::spec(fn(Bin) -> &[Instruction])]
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
///
/// # 契約
/// - 後: 上位の積なら i64 への符号拡張、他の演算は何も無い
///
/// 篩型で絞らない: 命令の列はどの長さでも (演算ごとに決まる)
#[flux_rs::spec(fn(Bin) -> &[Instruction])]
pub(crate) const fn widen(op: Bin) -> &'static [Instruction<'static>] {
    match op {
        Bin::MulHigh => &[Instruction::I64ExtendI32S],
        Bin::MulHighU => &[Instruction::I64ExtendI32U],
        Bin::Add | Bin::Sub | Bin::And | Bin::Or | Bin::Xor | Bin::Shl | Bin::Shr | Bin::Sar | Bin::Eq | Bin::Ult | Bin::Slt | Bin::Mul => &[],
    }
}
