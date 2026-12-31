//! ビットの需要: 値のどのビットが、ブロックの外から見える所 (作用と、状態へ書く値) に届くか。
//!
//! 状態へ書く EFLAGS は三通りに書く ([`FlagsWrite`]): 入口のまま (書かない)、遅延した形 (演算と引数、
//! 決めないビットだけ前の EFLAGS から)、値そのもの。遅延した形なら、前の EFLAGS の演算が決めるビット
//! は要らない。最適化の段は、入口の EFLAGS の要るビット ([`demand`] の `Input::Flags` の欄) が
//! 状態フラグを含むときだけ、状態に置かれた遅延したフラグを入口で作る。

use alloc::vec::Vec;

use sake_num::{Absent, OrAbsent as _};
use crate::ir::{Lanes, Bin, Block, Lazy, LazyOp, Node, Step, Un, Value};
use crate::isa::{Entry, Isa, LazyFlags, Statepoint, Word, amount};

/// 全てのビット。
pub const ALL: u32 = u32::MAX;

/// statepoint の EFLAGS の書き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlagsWrite<O = LazyOp> {
    /// 入口の EFLAGS のまま (状態の EFLAGS の欄は書かない)。
    Unchanged,
    /// 遅延した形 (演算と引数を書き、決めないビットは前の EFLAGS)。
    Lazy(Lazy<O>),
    /// 値そのもの。
    Value(Value),
}

/// 値 `value` が入口の EFLAGS そのものか。
///
/// # 契約
/// - 後: 値 `value` の定義が `Input::Flags` か @test(demanded_bits_cover_every_observed_bit)
#[must_use]
pub(crate) fn is_entry_flags<M: Isa>(block: &Block<M>, value: Value) -> bool {
    matches!(block.node(value), Some(Node::Input(input)) if input == M::Input::FLAGS)
}

/// 命令 `step` の後の EFLAGS の書き方。
///
/// # 契約
/// - 後: 遅延した形があれば Lazy、その形がなく入口の EFLAGS のままなら Unchanged、他は Value @test(demanded_bits_cover_every_observed_bit)
#[must_use]
pub fn flags_write<M: Isa>(block: &Block<M>, step: &Step<M>) -> FlagsWrite<M::LazyOp> {
    let flags = step.after().flags();
    if let Some(lazy) = step.lazy() {
        FlagsWrite::Lazy(lazy)
    } else if is_entry_flags(block, flags) {
        FlagsWrite::Unchanged
    } else {
        FlagsWrite::Value(flags)
    }
}

/// 遅延した形で書くとき、前の EFLAGS を状態の EFLAGS の欄へ書くか。
///
/// 前の EFLAGS が、再構成が読むビット (演算の決めないビットと、CF を入力とする演算は CF) で入口の EFLAGS と
/// 等しく、演算が全ての状態フラグを決めるなら書かない (状態の欄は、入口で遅延していても、状態フラグでないビットは正しい)。
/// CF を入力とする演算 (ADC・SBB) は、入力の CF が入口の CF と同じとは限らない (前の演算が CF を決めると畳み込まれる)
/// ので、CF も等しいときだけ書かない。
///
/// # 契約
/// - 後: 前の EFLAGS が再構成の読むビット (!prior_needs の外) で入口の EFLAGS と等しく (is_entry_outside)、演算が CF を残さなければ偽、他は真 @test(demanded_bits_cover_every_observed_bit)
#[must_use]
pub fn writes_prior<M: Isa>(block: &Block<M>, lazy: Lazy<M::LazyOp>) -> bool {
    lazy.op.keeps_some() || !is_entry_outside(block, lazy.prior, !prior_needs(lazy.op))
}

/// 値 `value` が、ビット `defines` の外で入口の EFLAGS と等しいか: 入口の EFLAGS そのものか、入口の EFLAGS と
/// 定数の And で、定数が `defines` の外のビットを全て持つもの (EFLAGS は下位 32 ビットの値)。
///
/// # 契約
/// - 後: 値 `value` の定義が `Input::Flags`、または `Input::Flags` と定数 `c` (`c | defines` が全てのビット) の And なら真 @test(demanded_bits_cover_every_observed_bit)
#[must_use]
pub(crate) fn is_entry_outside<M: Isa>(block: &Block<M>, value: Value, defines: u32) -> bool {
    let masked = |x: Value, c: Value| is_entry_flags(block, x) && matches!(block.node(c), Some(Node::Const(k)) if k.low() | defines == u32::MAX);
    is_entry_flags(block, value) || match block.node(value) {
        Some(Node::Bin(Bin::And, x, y)) => masked(x, y) || masked(y, x),
        Some(Node::Input(_) | Node::Const(_) | Node::Load(_) | Node::Bin(..) | Node::Un(..) | Node::Select(..) | Node::Wide(..) | Node::Packed(_)) | None => false,
    }
}

/// 命令 `step` の後の状態を書くのに要る値と、そのうち要るビット: レジスタと EIP は全て、EFLAGS は書き方
/// ([`flags_write`]) による (遅延した形は引数の全てと、前の EFLAGS を書くならその決めないビット)。
///
/// # 契約
/// - 後: レジスタ 8 つと EIP は全てのビット。EFLAGS は Unchanged なら無し、Lazy なら a と b の全てと (writes_prior なら) prior の演算が決めないビット、Value なら全て @test(demanded_bits_cover_every_observed_bit)
///
/// 戻り値は固定の長さの配列 (レジスタ 8 つ・EIP・EFLAGS の 3 つの欄) で、使わない欄は `None`。呼び出し側は
/// `into_iter().flatten()` で読む (最適化の段は命令ごとに呼ぶので、ヒープに割り当てない)。
#[must_use]
pub fn state_uses(block: &Block, step: &Step) -> [Option<(Value, u32)>; STATE_USES] {
    let after = step.after();
    let [r0, r1, r2, r3, r4, r5, r6, r7] = after.regs;
    let [f0, f1, f2] = match flags_write(block, step) {
        FlagsWrite::Unchanged => [None; 3],
        FlagsWrite::Lazy(lazy) => [Some((lazy.a, ALL)), Some((lazy.b, ALL)), writes_prior(block, lazy).then_some((lazy.prior, prior_needs(lazy.op)))],
        FlagsWrite::Value(value) => [Some((value, ALL)), None, None],
    };
    [Some((r0, ALL)), Some((r1, ALL)), Some((r2, ALL)), Some((r3, ALL)), Some((r4, ALL)), Some((r5, ALL)), Some((r6, ALL)), Some((r7, ALL)), Some((after.eip, ALL)), f0, f1, f2]
}

/// 遅延した演算が `prior` から読むビット: 決めないビットと、CF を入力とする演算 (ADC・SBB) は CF。
pub(crate) fn prior_needs<O: crate::isa::LazyFlags>(op: O) -> u32 {
    let reads = match op.recipe() {
        crate::isa::FlagRecipe::X86(kind, _) => matches!(kind, crate::ir::LazyKind::Adc | crate::ir::LazyKind::Sbb),
        crate::isa::FlagRecipe::Arm64(..) => false,
    };
    let cf = if reads { sake_cpu::Flags::CF } else { 0 };
    !op.defines() | cf
}

/// statepoint の後で EFLAGS の値そのものが要るときの、ブロックの中の需要の根:
/// 値そのものならその値、遅延した形なら再構成の材料 (演算は定数なので根に要らない)。入口のままなら無し。
///
/// # 契約
/// - 後: EFLAGS の値そのものを作るのに十分な需要の根。遅延した形の a・b は state_uses も根にする (重複してよい) @test(demanded_bits_cover_every_observed_bit)
#[must_use]
pub fn materialized_uses<M: Isa>(block: &Block<M>, step: &Step<M>) -> [Option<(Value, u32)>; 3] {
    match flags_write(block, step) {
        FlagsWrite::Unchanged => [None; 3],
        FlagsWrite::Lazy(lazy) => [Some((lazy.a, ALL)), Some((lazy.b, ALL)), Some((lazy.prior, prior_needs(lazy.op)))],
        FlagsWrite::Value(value) => [Some((value, ALL)), None, None],
    }
}

/// [`state_uses`] の欄の数 (レジスタ 8 つ・EIP・EFLAGS の 3 つ)。
pub const STATE_USES: usize = 12;

/// 最上位の要るビットから下の全てのビット (足し算・引き算・掛け算の結果の下位のビットは、引数の同じ桁から
/// 下だけで決まる)。
fn below<W: Word>(bits: W) -> W {
    if bits == W::from(0) { bits } else { W::MAX.wrapping_shr(bits.leading_zeros()) }
}

/// 一つの値 `target` の需要。式から参照されなければ、根の需要だけが届く。
/// 式から参照される値は通常の需要解析で求める。
///
/// # 契約
/// - 後: demand の target 番の値 (範囲の外は 0) @test(demanded_bits_cover_every_observed_bit)
#[must_use]
pub fn demand_at<M: Isa, R: Iterator<Item = (Value, M::Word)>>(block: &Block<M>, roots: R, target: Value) -> M::Word {
    let zero = M::Word::from(0);
    if block.node(target).is_none() { return zero; }
    let referenced = block.nodes.iter().any(|node| match *node {
        Node::Bin(_, a, b) => a == target || b == target,
        Node::Un(_, a) => a == target,
        Node::Select(a, b, c) | Node::Wide(_, a, b, c) => a == target || b == target || c == target,
        Node::Packed(op) => op.operands().into_iter().flatten().any(|value| value == target),
        Node::Const(_) | Node::Input(_) | Node::Load(_) => false,
    });
    if referenced {
        demand(block, roots).get(target.index()).copied().absent(Absent::PastEnd, zero)
    } else {
        let mut bits = zero;
        for (value, next) in roots {
            if value == target {
                bits = bits | next;
            }
        }
        bits
    }
}

/// 根 `roots` (値と要るビット) から辿った、各値の要るビット。どの根の値も、要るビットが同じなら、
/// 値の要らないビットを変えても変わらない (健全な上からの見積もり)。
///
/// # 契約
/// - 後: 値ごとの要るビット (値の数と同じ長さ)。根の要るビットを、演算ごとの規則 (定数とのビットごとの積・定数のシフトは桁を移し、和・差・積は最上位から下、割り算と他は全て) で使う値へ広げた和 @test(demanded_bits_cover_every_observed_bit)
#[must_use]
pub fn demand<M: Isa, R: Iterator<Item = (Value, M::Word)>>(block: &Block<M>, roots: R) -> Vec<M::Word> {
    let (zero, all) = (M::Word::from(0), M::Word::MAX);
    let mut need = alloc::vec![zero; block.nodes.len()];
    let add = |need: &mut Vec<M::Word>, value: Value, bits: M::Word| {
        if let Some(slot) = need.get_mut(value.index()) {
            *slot = *slot | bits;
        }
    };
    for (value, bits) in roots {
        add(&mut need, value, bits);
    }
    let constant = |value: Value| block.constant(value);
    for (at, node) in block.nodes.iter().copied().enumerate().rev() {
        let bits = need.get(at).copied().absent(Absent::PastEnd, zero);
        if bits == zero {
            continue;
        }
        match node {
            Node::Bin(op, a, b) => {
                let (to_a, to_b) = match op {
                    Bin::And => (bits & constant(b).absent(Absent::NotFound, all), bits & constant(a).absent(Absent::NotFound, all)),
                    Bin::Or | Bin::Xor => (bits, bits),
                    Bin::Add | Bin::Sub | Bin::Mul => (below(bits), below(bits)),
                    Bin::Shl => match constant(b) {
                        Some(by) => (bits.wrapping_shr(amount(by)), all),
                        None => (all, all),
                    },
                    Bin::Shr => match constant(b) {
                        Some(by) => (bits.wrapping_shl(amount(by)), all),
                        None => (all, all),
                    },
                    Bin::Sar | Bin::Eq | Bin::Ult | Bin::Slt | Bin::MulHigh | Bin::MulHighU => (all, all),
                };
                add(&mut need, a, to_a);
                add(&mut need, b, to_b);
            }
            Node::Un(Un::Ctz | Un::Clz, a) => add(&mut need, a, all),
            // 割り算はどの桁も被除数と除数の全てのビットで決まる。
            Node::Wide(_, hi, lo, divisor) => {
                add(&mut need, hi, all);
                add(&mut need, lo, all);
                add(&mut need, divisor, all);
            }
            Node::Select(c, a, b) => {
                add(&mut need, c, all);
                add(&mut need, a, bits);
                add(&mut need, b, bits);
            }
            Node::Packed(op) => {
                for operand in op.operands().into_iter().flatten() {
                    add(&mut need, operand, all);
                }
            }
            Node::Const(_) | Node::Input(_) | Node::Load(_) => {}
        }
    }
    need
}
