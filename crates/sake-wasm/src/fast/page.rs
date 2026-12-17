//! 番地の SSA から、幅の分だけ 4 KiB の頁に入ることを証明する。表の印、権限、メモリの作用は変えない。

use sake_ssa::ir::{Bin, Block, Node, Value};

use super::PAGE;

/// 下位の連続する `bits` 個が分かる (`residue < 2^bits`)。
#[derive(Clone, Copy)]
struct Low {
    bits: u32,
    residue: u32,
}

impl Low {
    /// 下位のビットに絞る。4 KiB の境だけを調べるので上位のビットは捨てる。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 下位 min(bits, PAGE_BITS) ビットの値は residue の同じビット
    const fn new(bits: u32, residue: u32) -> Self {
        let bits = if bits <= crate::dispatch::PAGE_BITS { bits } else { crate::dispatch::PAGE_BITS };
        let mask = 1u32.wrapping_shl(bits).saturating_sub(1);
        Self { bits, residue: residue & mask }
    }

    /// # 契約
    /// - 前: なし
    /// - 後: 下位に確実に連続する 0 の個数
    fn zeros(self) -> u32 {
        self.bits.min(self.residue.trailing_zeros())
    }
}

/// 調べられなかった番地に関する仮定はない。
const UNKNOWN: Low = Low { bits: 0, residue: 0 };
/// 一つの番地のために読む値の数。共有の部分式や深い式でもこれ以上訪ねない。
const VISITS: u32 = 24;

/// 知っている下位ビットの長さを、二項演算から保守的に求める。
///
/// # 契約
/// - 前: a と b は各引数の確実な下位ビット
/// - 後: 32 ビット演算 op の結果の確実な下位ビット。左シフトは別に扱う
fn binary(op: Bin, a: Low, b: Low) -> Low {
    let bits = match op {
        Bin::Add | Bin::Sub | Bin::Xor => a.bits.min(b.bits),
        // 片方の下位 n ビットが全て 0 なら、もう片方が不明でもその n ビットは 0。
        Bin::And => a.bits.min(b.bits).max(a.zeros()).max(b.zeros()),
        // 片方の下位 n ビットが全て 1 なら、もう片方が不明でもその n ビットは 1。
        Bin::Or => a.bits.min(b.bits).max(a.residue.trailing_ones()).max(b.residue.trailing_ones()),
        // (a + k*2^m)(b + l*2^n) - ab の各項は少なくともこの数の 0 を持つ。
        Bin::Mul => a.bits.saturating_add(b.zeros()).min(b.bits.saturating_add(a.zeros())),
        Bin::Shl | Bin::Shr | Bin::Sar | Bin::Eq | Bin::Ult | Bin::Slt | Bin::MulHigh | Bin::MulHighU => return UNKNOWN,
    };
    Low::new(bits, op.apply(a.residue, b.residue))
}

/// SSA の番地式に沿って下位ビットを読む。レジスタの入口値、メモリの値、セグメント基底は不明。
///
/// # 契約
/// - 前: なし
/// - 後: value の確実な下位ビット。下位ビットを導けない式と、予算が尽きた枝は不明
/// - 変える: left
fn low(block: &Block, value: Value, left: &mut u32) -> Low {
    let Some(rest) = left.checked_sub(1) else { return UNKNOWN };
    *left = rest;
    match block.node(value) {
        Some(Node::Const(k)) => Low::new(crate::dispatch::PAGE_BITS, k),
        Some(Node::Bin(Bin::Shl, a, b)) => {
            let Some(Node::Const(k)) = block.node(b) else { return UNKNOWN };
            let by = k & 31;
            let a = low(block, a, left);
            Low::new(a.bits.saturating_add(by), a.residue.wrapping_shl(by))
        }
        Some(Node::Bin(op, a, b)) => {
            let a = low(block, a, left);
            let b = low(block, b, left);
            binary(op, a, b)
        }
        Some(Node::Select(_, a, b)) => {
            let a = low(block, a, left);
            let b = low(block, b, left);
            Low::new(a.bits.min(b.bits).min((a.residue ^ b.residue).trailing_zeros()), a.residue)
        }
        Some(Node::Input(_) | Node::Load(_) | Node::Un(..) | Node::Wide(..)) | None => UNKNOWN,
    }
}

/// サイズ `bytes` のアクセスが必ず一つの頁の中か。
///
/// # 契約
/// - 前: bytes はアクセスの幅
/// - 後: 真なら `(addr & IN_PAGE) <= PAGE - bytes` は全ての入口状態で成り立つ @test(the_compiler_respects_gate_limit_and_wrapping_addresses)
pub(crate) fn contains(block: &Block, addr: Value, bytes: u32) -> bool {
    if bytes <= 1 || bytes > PAGE {
        return false;
    }
    let mut left = VISITS;
    let known = low(block, addr, &mut left);
    // 頁 (2^12) の中の番地は、2^bits ごとの区画で同じ位置にある。最後の区画でも終端をはみ出さないか。
    let stride = 1u32.wrapping_shl(known.bits);
    known.residue.saturating_add(bytes) <= stride
}
