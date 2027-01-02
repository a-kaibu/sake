//! 最適化の段の XMM の局所変数: ブロックが読み書きする XMM の 64 ビットの半分 (欄 2h と 2h+1) を i64 の局所変数に
//! 置く。入口で状態の記憶から一度だけ読み、抜けるときだけ書いた半分を記憶へ書き戻す。周を繰り返すときは局所変数の
//! まま次の周へ持ち越す (記憶へ書かない)。
//!
//! 抜け道が局所変数を書き戻すので、命令の中で XMM を書いた後に抜けないこと (`Block::well_formed`: 最初の確定の
//! 作用の後は XMM の書き込みだけ) が、抜けたときの記憶を命令の前か後の状態にする。
//!
//! 浮動小数点の計算の二つ目のオペランドがすぐ前の同じ半分の欄の読み出しなら、計算は
//! 半分の局所変数を直に読む ([`Plan::direct`])。そのとき読み出しの値を他に使わなければ、読み出しは命令を作らない
//! ([`Plan::silent`])。

use sake_cpu::ieee::Size;
use sake_num::{Absent, Clamped, OrAbsent as _};
use sake_ssa::ir::{Block, Effect, Float, Span, Unit, Value};
use sake_ssa::isa::Statepoint;

mod halves;
mod pairs;
use self::pairs::{direct_vector, direct_half, wide_pair, copy_pair, halves_stored, in_pair};

/// 半分の下位にある、入力の番人を通ることが分かったスカラー値。確かな欄の型は `size` に限る。
#[derive(Clone, Copy, Debug)]
pub(super) struct ScalarFact {
    /// 単精度の下位 32 ビットか、倍精度の 64 ビットか。
    pub(super) size: Size,
    /// 今の周に符号付き i32 から変換した値 (丸めを含めて絶対値は 0 または 1..=2^31)。
    /// 半分をそのまま写した場合だけ引き継ぐ。普通の演算や欄を書き換えた場合には仮定しない。
    pub(super) from_i32: bool,
}

/// 半分の数 (XMM 8 つの二つずつ)。
pub(crate) const HALVES: usize = 16;

/// 半分の番号: XMM `xmm` の欄 `lane` を含む半分。
pub(crate) fn half(xmm: u8, lane: u8) -> usize {
    usize::from(xmm & 7).saturating_mul(2).saturating_add(usize::from((lane & 3) >> 1))
}

/// 半分 `half` のビット (半分の集まりの中の位置)。
pub(crate) fn bit(half: usize) -> u16 {
    u32::try_from(half).ok().and_then(|half| 1u16.checked_shl(half)).absent(Absent::OutOfRange, 0)
}

/// パックの計算と MMX の計算の二つ目のオペランドを直に読む所 ([`Plan::vector`])。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Vector {
    /// XMM レジスタ (二つの半分の局所変数か、その v128 の写し)。
    Xmm(u8),
    /// 受け渡しの領域 (パックの計算は 16 バイト、MMX の計算は 8 バイト。すぐ前の広い読み出しが写した)。
    Scratch,
}

/// ブロックの XMM の局所変数の割り当てと、直に読む計算。
#[derive(Debug)]
pub(crate) struct Plan {
    /// 半分ごとの局所変数 (読むか書く半分だけ)。
    pub(crate) locals: [Option<u32>; HALVES],
    /// 書く半分のビット (半分の番号の位置)。
    pub(crate) written: u16,
    /// 作用ごとに、浮動小数点の計算の二つ目のオペランドを直に読む半分。
    pub(crate) direct: Vec<Option<usize>>,
    /// 作用ごとに、値を作らない XMM の欄の読み出しか広い読み出しの欄か (値を直に読む計算と組だけが使う)。
    pub(crate) silent: Vec<bool>,
    /// 作用ごとに、次の作用と組にして一度に書く XMM の欄の書き込みの一つ目か (同じ半分の下位と上位の欄。一つ目は命令を
    /// 作らず、二つ目が半分を一度に書く)。
    pub(crate) paired: Vec<bool>,
    /// 作用ごとに、組の二つ目で、二つの値が受け渡しの領域の同じ 8 バイトの欄の読み出し (広い読み出しの欄 2j・2j+1)
    /// なら、その 8 バイトの位置 (受け渡しの領域の中のバイト)。半分はそこから直に読む。
    pub(crate) wide: Vec<Option<u32>>,
    /// 作用ごとに、広い書き込みの値が 8 バイトごとに一つの XMM の半分の下位と上位の欄の読み出しなら、その半分 (下位の
    /// 8 バイトから。8 バイトの書き込みでは二つ目は使わない)。読み出しから書き込みまでの作用は XMM の欄の読み出し
    /// だけ (持ち上げが一つの命令の中で作る形) なので、その間に半分は変わらない。
    pub(crate) store_halves: Vec<Option<[usize; 2]>>,
    /// 作用ごとに、組の二つ目で、二つの値が一つの XMM の半分の下位と上位の欄の読み出し (128・64 ビットのレジスタの間の
    /// 移動が作る形) なら、読む半分。半分は局所変数を丸ごと写す (欄に分けて組み直さない)。
    pub(crate) copy: Vec<Option<usize>>,
    /// 作用ごとに、パックの計算と MMX の計算の二つ目のオペランドを直に読む所。
    pub(crate) vector: Vec<Option<Vector>>,
    /// XMM ごとの v128 の写しの局所変数 (パックの計算が読むか書く XMM だけ。半分の局所変数の後)。
    pub(crate) vectors: [Option<u32>; 8],
    /// パックの計算の作業用の v128 の局所変数の最初 (二つ目のオペランドと結果の二つ)。パックの計算が無ければ None。
    pub(crate) work: Option<u32>,
    /// 局所変数の数 (i64 の半分)。
    pub(crate) count: u32,
    /// v128 の局所変数の数 (写しと作業用)。
    pub(crate) vector_count: u32,
}

/// パックの計算の作業用の v128 の局所変数の数 (二つ目のオペランドと結果)。
pub(crate) const VECTOR_WORK: u32 = 2;

/// XMM `xmm` の二つの半分のビット。
fn both(xmm: u8) -> u16 {
    bit(half(xmm, 0)) | bit(half(xmm, 2))
}

/// 作用 `effect` が書く半分のビット。
fn writes(effect: Effect) -> u16 {
    match effect {
        Effect::XmmStore { xmm, lane, value: _ } => bit(half(xmm, lane)),
        Effect::Float(Float::Scalar { dst, op: _, size: _, low: _, high: _ } | Float::FromInt { dst, size: _, value: _ } | Float::Resize { dst, .. }) => bit(half(dst, 0)),
        Effect::Float(Float::Packed { dst, .. } | Float::FromInts { dst, .. } | Float::Vector { dst, .. } | Float::Shift { dst, .. }) => both(dst),
        Effect::Float(Float::ToInt { .. } | Float::ToIntPair { .. } | Float::CompareFlags { .. }) | Effect::XmmLoad { .. } | Effect::Load { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } | Effect::Mxcsr | Effect::X87Wait | Effect::X87(_) => 0,
    }
}

/// 作用 `effect` が読む半分のビット。
fn reads(effect: Effect) -> u16 {
    match effect {
        Effect::XmmLoad { xmm, lane } | Effect::XmmStore { xmm, lane, value: _ } => bit(half(xmm, lane)),
        Effect::Float(Float::Scalar { dst, op: _, size: _, low: _, high: _ } | Float::FromInt { dst, size: _, value: _ } | Float::Resize { dst, .. } | Float::CompareFlags { a: dst, .. }) => bit(half(dst, 0)),
        Effect::Float(Float::Packed { dst, .. } | Float::FromInts { dst, .. } | Float::Vector { dst, .. } | Float::Shift { dst, .. }) => both(dst),
        Effect::Float(Float::ToInt { .. } | Float::ToIntPair { .. }) | Effect::Load { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } | Effect::Mxcsr | Effect::X87Wait | Effect::X87(_) => 0,
    }
}

/// ブロック `block` の XMM の局所変数を、半分と v128 のそれぞれで 0 から割り当てる ([`Plan::place`] が置く)。
pub(crate) fn plan(block: &Block, loaded: &[Option<usize>]) -> Plan {
    let effects = &block.effects;
    // XMM も MM レジスタも触らないブロック (ほとんど全て) は何も割り当てず、作用ごとの並びも作らない (確保しない)。
    if !effects.iter().any(|effect| effect.touches_xmm() || super::mmx::step_of(*effect).is_some()) {
        return Plan { locals: [None; HALVES], written: 0, direct: Vec::new(), silent: Vec::new(), paired: Vec::new(), wide: Vec::new(), copy: Vec::new(), store_halves: Vec::new(), vector: Vec::new(), vectors: [None; 8], work: None, count: 0, vector_count: 0 };
    }
    let mut touched = 0u16;
    let mut written = 0u16;
    for effect in effects {
        touched |= reads(*effect) | writes(*effect);
        written |= writes(*effect);
    }
    let mut locals = [None; HALVES];
    let mut count = 0u32;
    for (half, slot) in locals.iter_mut().enumerate() {
        if touched & bit(half) != 0 {
            *slot = Some(count);
            count = count.saturating_add(1);
        }
    }
    let direct: Vec<Option<usize>> = effects
        .iter()
        .enumerate()
        .map(|(k, effect)| match *effect {
            Effect::Float(Float::Scalar { size, low, high, op: _, dst: _ } | Float::ToInt { size, low, high, fraction: _ } | Float::Resize { from: size, low, high, dst: _ } | Float::CompareFlags { size, low, high, signaling: _, a: _ }) => direct_half(block, k, size, low, high),
            // シフトの量は 64 ビット。
            Effect::Float(Float::Shift { count: [low, high], op: _, lane: _, dst: _ }) => direct_half(block, k, Size::Double, low, high),
            Effect::Float(Float::FromInt { .. } | Float::FromInts { .. } | Float::ToIntPair { .. } | Float::Packed { .. } | Float::Vector { .. }) | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Load { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } | Effect::Mxcsr | Effect::X87Wait | Effect::X87(_) => None,
        })
        .collect();
    let vector: Vec<Option<Vector>> = effects
        .iter()
        .enumerate()
        .map(|(k, effect)| match *effect {
            Effect::Float(Float::Packed { src, op: _, size: _, dst: _ } | Float::Vector { src, op: _, dst: _ }) => direct_vector(block, k, &src, Span::Sixteen),
            Effect::X87(step) if matches!(step.op, Unit::Mmx(_)) => direct_vector(block, k, &step.src, Span::Eight),
            Effect::Float(Float::Scalar { .. } | Float::FromInt { .. } | Float::FromInts { .. } | Float::ToInt { .. } | Float::ToIntPair { .. } | Float::Resize { .. } | Float::CompareFlags { .. } | Float::Shift { .. }) | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Load { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } | Effect::Mxcsr | Effect::X87Wait | Effect::X87(_) => None,
        })
        .collect();
    // v128 の写し: パックの計算と量を読むシフトが書く XMM と、パックの計算が直に読む XMM。
    let mut packed = 0u8;
    for (effect, source) in effects.iter().zip(&vector) {
        if let Effect::Float(Float::Packed { dst, .. } | Float::Vector { dst, .. } | Float::Shift { dst, .. }) = *effect {
            packed |= 1u8 << (dst & 7);
            if let Some(Vector::Xmm(reg)) = source {
                packed |= 1u8 << (reg & 7);
            }
        }
    }
    let mut vectors = [None; 8];
    let mut vector_count = 0u32;
    for (xmm, slot) in vectors.iter_mut().enumerate() {
        if packed & 1u8.unbounded_shl(u32::clamped(xmm)) != 0 {
            *slot = Some(vector_count);
            vector_count = vector_count.saturating_add(1);
        }
    }
    let work = (packed != 0).then_some(vector_count);
    if work.is_some() {
        vector_count = vector_count.saturating_add(VECTOR_WORK);
    }
    // 組の一つ目 (下位の欄) は何も作らず、二つ目 (上位の欄) が二つの値で半分を一度に書く。
    let paired: Vec<bool> = effects
        .iter()
        .zip(effects.iter().skip(1).map(Some).chain([None]))
        .map(|(effect, next)| {
            if let Effect::XmmStore { xmm, lane, value: _ } = *effect
                && let Some(Effect::XmmStore { xmm: next_xmm, lane: next_lane, value: _ }) = next.copied()
            {
                lane & 1 == 0 && next_xmm == xmm && next_lane == lane.saturating_add(1)
            } else {
                false
            }
        })
        .collect();
    let wide: Vec<Option<u32>> = (0..effects.len()).map(|k| wide_pair(block, &paired, k)).collect();
    let copy: Vec<Option<usize>> = (0..effects.len()).map(|k| if wide.get(k).copied().flatten().is_some() { None } else { copy_pair(block, &paired, k) }).collect();
    // 値の使い道の数 (直に読む計算のオペランドと、受け渡しの領域から直に読む組の値は数えない)。
    let mut uses = vec![0u32; block.nodes.len()];
    let mut count_use = |value: Value| {
        if let Some(slot) = uses.get_mut(value.index()) {
            *slot = slot.saturating_add(1);
        }
    };
    for node in &block.nodes {
        crate::ops::operands(*node).into_iter().flatten().for_each(&mut count_use);
    }
    let store_halves: Vec<Option<[usize; 2]>> = (0..effects.len()).map(|k| halves_stored(block, k)).collect();
    for (k, ((effect, direct), source)) in effects.iter().zip(&direct).zip(&vector).enumerate() {
        let fused_pair = in_pair(&wide, k) || in_pair(&copy, k);
        match (*effect, store_halves.get(k).copied().flatten()) {
            // 半分から書く広い書き込みは番地だけを使う。
            (Effect::StoreWide { addr, chunk: _ }, Some(_)) => count_use(addr),
            _ if direct.is_none() && source.is_none() && !fused_pair => effect.operands().for_each(&mut count_use),
            _ => {}
        }
    }
    for step in &block.steps {
        step.after().values().for_each(&mut count_use);
        step.lazy().iter().flat_map(|lazy| lazy.values()).for_each(&mut count_use);
    }
    let silent = effects
        .iter()
        .enumerate()
        .map(|(k, effect)| {
            matches!(effect, Effect::XmmLoad { .. } | Effect::LoadLane { .. })
                && loaded.get(k).copied().flatten().is_none_or(|at| uses.get(at).copied().absent(Absent::PastEnd, 0) == 0)
        })
        .collect();
    Plan { locals, written, direct, silent, paired, wide, store_halves, copy, vector, vectors, work, count, vector_count }
}

/// 半分の下位の欄と上位の欄のビット。
pub(crate) const LOW_LANE: u64 = 0xFFFF_FFFF;
pub(crate) const HIGH_LANE: u64 = !LOW_LANE;

/// 半分 `half` の状態の記憶の位置。
fn half_offset(half: usize) -> u32 {
    let xmm = u8::clamped(half >> 1);
    let lane = if half & 1 == 0 { 0 } else { 2 };
    crate::abi::xmm_lane(xmm, lane)
}
