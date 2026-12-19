//! ビットの需要: 値のどのビットが、ブロックの外から見える所 (作用と、状態へ書く値) に届くか。
//!
//! 状態へ書く EFLAGS は三通りに書く ([`FlagsWrite`]): 入口のまま (書かない)、遅延した形 (演算と引数、
//! 決めないビットだけ前の EFLAGS から)、値そのもの。遅延した形なら、前の EFLAGS の演算が決めるビット
//! は要らない。最適化の段は、入口の EFLAGS の要るビット ([`demand`] の `Input::Flags` の欄) が
//! 状態フラグを含むときだけ、状態に置かれた遅延したフラグを入口で作る。

use alloc::vec::Vec;

use crate::ir::{Bin, Block, Input, Lazy, Node, Step, Un, Value};

/// 全てのビット。
pub const ALL: u32 = u32::MAX;

/// statepoint の EFLAGS の書き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlagsWrite {
    /// 入口の EFLAGS のまま (状態の EFLAGS の欄は書かない)。
    Unchanged,
    /// 遅延した形 (演算と引数を書き、決めないビットは前の EFLAGS)。
    Lazy(Lazy),
    /// 値そのもの。
    Value(Value),
}

/// 値 `value` が入口の EFLAGS そのものか。
///
/// # 契約
/// - 後: 値 `value` の定義が `Input::Flags` か @test(demanded_bits_cover_every_observed_bit)
#[must_use]
pub fn is_entry_flags(block: &Block, value: Value) -> bool {
    block.node(value) == Some(Node::Input(Input::Flags))
}

/// 命令 `step` の後の EFLAGS の書き方。
///
/// # 契約
/// - 後: 入口の EFLAGS のままなら Unchanged、遅延した形があれば Lazy、なければ Value @test(demanded_bits_cover_every_observed_bit)
#[must_use]
pub fn flags_write(block: &Block, step: &Step) -> FlagsWrite {
    if is_entry_flags(block, step.after.flags) {
        FlagsWrite::Unchanged
    } else if let Some(lazy) = step.lazy {
        FlagsWrite::Lazy(lazy)
    } else {
        FlagsWrite::Value(step.after.flags)
    }
}

/// 遅延した形で書くとき、前の EFLAGS を状態の EFLAGS の欄へ書くか: 前の EFLAGS が演算の決めないビットで入口の
/// EFLAGS と等しく、演算が全ての状態フラグを決めるなら書かない (状態の欄は、入口で遅延していても、状態フラグでないビットは
/// 正しい)。
///
/// # 契約
/// - 後: 前の EFLAGS が演算の決めないビットで入口の EFLAGS と等しく (is_entry_outside)、演算が CF を残さなければ偽、他は真 @test(demanded_bits_cover_every_observed_bit)
#[must_use]
pub fn writes_prior(block: &Block, lazy: Lazy) -> bool {
    lazy.op.keeps_carry || !is_entry_outside(block, lazy.prior, lazy.op.defines())
}

/// 値 `value` が、ビット `defines` の外で入口の EFLAGS と等しいか: 入口の EFLAGS そのものか、入口の EFLAGS と
/// 定数の And で、定数が `defines` の外のビットを全て持つもの。
///
/// # 契約
/// - 後: 値 `value` の定義が `Input::Flags`、または `Input::Flags` と定数 `c` (`c | defines` が全てのビット) の And なら真 @test(demanded_bits_cover_every_observed_bit)
#[must_use]
///
/// 篩型で絞らない: 決めるビットはどの並びでも (外のビットとの比較は全ての値で意味を持つ)
#[flux_rs::spec(fn(&Block, Value, u32) -> bool)]
pub fn is_entry_outside(block: &Block, value: Value, defines: u32) -> bool {
    let masked = |x: Value, c: Value| is_entry_flags(block, x) && matches!(block.node(c), Some(Node::Const(k)) if k | defines == u32::MAX);
    match block.node(value) {
        Some(Node::Input(Input::Flags)) => true,
        Some(Node::Bin(Bin::And, x, y)) => masked(x, y) || masked(y, x),
        Some(Node::Input(_) | Node::Const(_) | Node::Load(_) | Node::Bin(..) | Node::Un(..) | Node::Select(..) | Node::Wide(..)) | None => false,
    }
}

/// 命令 `step` の後の状態を書くのに要る値と、そのうち要るビット: レジスタと EIP は全て、EFLAGS は書き方
/// ([`flags_write`]) による (遅延した形は引数の全てと、前の EFLAGS を書くならその決めないビット)。
///
/// # 契約
/// - 後: レジスタ 8 つと EIP は全てのビット。EFLAGS は Unchanged なら無し、Lazy なら a と b の全てと (writes_prior なら) prior の演算が決めないビット、Value なら全て @test(demanded_bits_cover_every_observed_bit)
#[must_use]
pub fn state_uses(block: &Block, step: &Step) -> StateUses {
    let mut items = [None; SLOTS];
    let mut len = 0usize;
    for value in step.after.regs.into_iter().chain([step.after.eip]) {
        if let Some(slot) = items.get_mut(len) {
            *slot = Some((value, ALL));
        }
        len = len.wrapping_add(1);
    }
    let flags: [Option<(Value, u32)>; 3] = match flags_write(block, step) {
        FlagsWrite::Unchanged => [None; 3],
        FlagsWrite::Lazy(lazy) => [Some((lazy.a, ALL)), Some((lazy.b, ALL)), writes_prior(block, lazy).then_some((lazy.prior, !lazy.op.defines()))],
        FlagsWrite::Value(value) => [Some((value, ALL)), None, None],
    };
    for entry in flags.into_iter().flatten() {
        if let Some(slot) = items.get_mut(len) {
            *slot = Some(entry);
        }
        len = len.wrapping_add(1);
    }
    StateUses { items, at: 0 }
}

/// 要る値の列の入れ物の大きさ (レジスタ 8・EIP・フラグの 3 個まで)。
const SLOTS: usize = 12;

/// 状態を書くのに要る値の列。確保しない: 大きさに上限があるので配列に持つ (翻訳は命令ごとに読む。
/// Vec だと命令ごとの確保が最適化の段の生成で倍になる — scripts/ci/bench.sh の alloc_bytes)。
/// 中身は前から隙間なく詰めてあり、最初の `None` が列の終わり。
pub struct StateUses {
    items: [Option<(Value, u32)>; SLOTS],
    at: usize,
}

impl Iterator for StateUses {
    type Item = (Value, u32);

    ///
    /// 篩型で絞らない: 値はグラフのノードの番号で、ビットの需要は演算ごとの規則で決まる見積もり
    #[flux_rs::spec(fn(&mut Self) -> Option<(Value, u32)>)]
    fn next(&mut self) -> Option<(Value, u32)> {
        let item = self.items.get(self.at).copied().flatten()?;
        self.at = self.at.wrapping_add(1);
        Some(item)
    }
}

/// 最上位の要るビットから下の全てのビット (足し算・引き算・掛け算の結果の下位のビットは、引数の同じ桁から
/// 下だけで決まる)。
///
/// # 契約
/// - 後: `bits` の最上位の 1 のビットから下を全て 1 にした値 (0 なら 0)
///
/// 篩型で絞らない: ビットの並びはどの値でも (最上位から下へ広げる写像は全ての値で定義できる)
#[flux_rs::spec(fn(u32) -> u32)]
const fn below(bits: u32) -> u32 {
    if bits == 0 { 0 } else { u32::MAX >> bits.leading_zeros() }
}

/// 根 `roots` (値と要るビット) から辿った、各値の要るビット。どの根の値も、要るビットが同じなら、
/// 値の要らないビットを変えても変わらない (健全な上からの見積もり)。
///
/// # 契約
/// - 後: 値ごとの要るビット (値の数と同じ長さ)。根の要るビットを、演算ごとの規則 (定数とのビットごとの積・定数のシフトは桁を移し、和・差・積は最上位から下、割り算と他は全て) で使う値へ広げた和 @test(demanded_bits_cover_every_observed_bit)
#[must_use]
///
/// 篩型で絞らない: ビットの需要は演算ごとの規則で広げる上からの見積もりで、一つの値の篩型には書けない
#[flux_rs::spec(fn<R>(&Block, R) -> Vec<u32>)]
pub fn demand<R: Iterator<Item = (Value, u32)>>(block: &Block, roots: R) -> Vec<u32> {
    let mut need = alloc::vec![0u32; block.nodes.len()];
    let add = |need: &mut Vec<u32>, value: Value, bits: u32| {
        if let Some(slot) = need.get_mut(value.index()) {
            *slot |= bits;
        }
    };
    for (value, bits) in roots {
        add(&mut need, value, bits);
    }
    let constant = |value: Value| match block.node(value) {
        Some(Node::Const(k)) => Some(k),
        Some(Node::Input(_) | Node::Load(_) | Node::Bin(..) | Node::Un(..) | Node::Select(..) | Node::Wide(..)) | None => None,
    };
    for at in (0..block.nodes.len()).rev() {
        let bits = need.get(at).copied().unwrap_or(0);
        if bits == 0 {
            continue;
        }
        match block.nodes.get(at).copied() {
            Some(Node::Bin(op, a, b)) => {
                let (to_a, to_b) = match op {
                    Bin::And => (bits & constant(b).unwrap_or(ALL), bits & constant(a).unwrap_or(ALL)),
                    Bin::Or | Bin::Xor => (bits, bits),
                    Bin::Add | Bin::Sub | Bin::Mul => (below(bits), below(bits)),
                    Bin::Shl => match constant(b) {
                        Some(by) => (bits >> (by & 31), ALL),
                        None => (ALL, ALL),
                    },
                    Bin::Shr => match constant(b) {
                        Some(by) => (bits << (by & 31), ALL),
                        None => (ALL, ALL),
                    },
                    Bin::Sar | Bin::Eq | Bin::Ult | Bin::Slt | Bin::MulHigh | Bin::MulHighU => (ALL, ALL),
                };
                add(&mut need, a, to_a);
                add(&mut need, b, to_b);
            }
            Some(Node::Un(Un::Ctz | Un::Clz, a)) => add(&mut need, a, ALL),
            // 割り算はどの桁も被除数と除数の全てのビットで決まる。
            Some(Node::Wide(_, hi, lo, divisor)) => {
                for operand in [hi, lo, divisor] {
                    add(&mut need, operand, ALL);
                }
            }
            Some(Node::Select(c, a, b)) => {
                add(&mut need, c, ALL);
                add(&mut need, a, bits);
                add(&mut need, b, bits);
            }
            Some(Node::Const(_) | Node::Input(_) | Node::Load(_)) | None => {}
        }
    }
    need
}
