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
use sake_ssa::ir::{Block, Effect, EffectId, Float, Node, Span, Unit, Value};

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
///
/// # 契約
/// - 後: xmm * 2 + lane / 2 (xmm は 0..8、lane は 0..4 に丸める)
///
/// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
#[flux_rs::spec(fn(u8, u8) -> usize)]
pub(crate) fn half(xmm: u8, lane: u8) -> usize {
    usize::from(xmm & 7).saturating_mul(2).saturating_add(usize::from((lane & 3) >> 1))
}

/// 半分 `half` のビット (半分の集まりの中の位置)。
///
/// # 契約
/// - 後: 1 << half (16 以上なら 0)
///
/// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
#[flux_rs::spec(fn(usize) -> u16)]
pub(crate) fn bit(half: usize) -> u16 {
    u32::try_from(half).ok().and_then(|half| 1u16.checked_shl(half)).unwrap_or(0)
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
///
/// # 契約
/// - 後: 欄 0・1 の半分と欄 2・3 の半分のビット
///
/// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
#[flux_rs::spec(fn(u8) -> u16)]
fn both(xmm: u8) -> u16 {
    bit(half(xmm, 0)) | bit(half(xmm, 2))
}

/// 作用 `effect` が書く半分のビット。
///
/// # 契約
/// - 後: XMM の欄の書き込みはその欄の半分、スカラーの計算と整数からの変換は書く XMM の下位の半分、パックの計算と CVTDQ2PD と量を読むシフトは書く XMM の二つの半分。他 (整数への変換を含む) は 0
///
/// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
#[flux_rs::spec(fn(Effect) -> u16)]
fn writes(effect: Effect) -> u16 {
    match effect {
        Effect::XmmStore { xmm, lane, value: _ } => bit(half(xmm, lane)),
        Effect::Float(Float::Scalar { dst, op: _, size: _, low: _, high: _ } | Float::FromInt { dst, size: _, value: _ } | Float::Resize { dst, .. }) => bit(half(dst, 0)),
        Effect::Float(Float::Packed { dst, .. } | Float::FromInts { dst, .. } | Float::Vector { dst, .. } | Float::Shift { dst, .. }) => both(dst),
        Effect::Float(Float::ToInt { .. } | Float::CompareFlags { .. }) | Effect::XmmLoad { .. } | Effect::Load { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } | Effect::Mxcsr | Effect::X87Wait | Effect::X87(_) => 0,
    }
}

/// 作用 `effect` が読む半分のビット。
///
/// # 契約
/// - 後: XMM の欄の読み出しと書き込み (書かない欄を残す) はその欄の半分、スカラーの計算と整数からの変換は書く XMM の下位の半分、パックの計算と CVTDQ2PD と量を読むシフトは書く XMM の二つの半分。他 (整数への変換を含む) は 0
///
/// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
#[flux_rs::spec(fn(Effect) -> u16)]
fn reads(effect: Effect) -> u16 {
    match effect {
        Effect::XmmLoad { xmm, lane } | Effect::XmmStore { xmm, lane, value: _ } => bit(half(xmm, lane)),
        Effect::Float(Float::Scalar { dst, op: _, size: _, low: _, high: _ } | Float::FromInt { dst, size: _, value: _ } | Float::Resize { dst, .. } | Float::CompareFlags { a: dst, .. }) => bit(half(dst, 0)),
        Effect::Float(Float::Packed { dst, .. } | Float::FromInts { dst, .. } | Float::Vector { dst, .. } | Float::Shift { dst, .. }) => both(dst),
        Effect::Float(Float::ToInt { .. }) | Effect::Load { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } | Effect::Mxcsr | Effect::X87Wait | Effect::X87(_) => 0,
    }
}

/// 値 `value` が XMM の欄の読み出しの値なら、その作用の番号と半分と欄。
///
/// # 契約
/// - 拒む: 値が XMM の欄の読み出しの値でなければ None
/// - 後: 値が Node::Load(k) で作用 k が XmmLoad なら (k, 半分, 欄)
///
/// 篩型で絞らない: 位置はどの値でも (並びを探すだけ)
#[flux_rs::spec(fn(&Block, Value) -> Option<(usize, usize, u8)>)]
fn xmm_read(block: &Block, value: Value) -> Option<(usize, usize, u8)> {
    let Some(Node::Load(k)) = block.node(value) else { return None };
    let k = k.index();
    match block.effects.get(k).copied()? {
        Effect::XmmLoad { xmm, lane } => Some((k, half(xmm, lane), lane & 3)),
        Effect::Load { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } | Effect::Mxcsr | Effect::X87Wait | Effect::X87(_) | Effect::XmmStore { .. } | Effect::Float(_) => None,
    }
}

/// 作用 `k` のパックの計算 (欄は四つ) か MMX の計算 (欄は二つ) の二つ目のオペランド `src` を直に読める所: すぐ前の作用が
/// 一つの XMM の欄の 0 からの読み出しならその XMM、大きさ `span` の広い読み出し (その一つ前の作用) の欄の 0 からの読み出しなら受け渡しの
/// 領域 (持ち上げが計算の命令の中で作る形)。読み出しと計算の間に作用が無いので、その間に XMM も受け渡しの領域も
/// 変わらない。
///
/// # 契約
/// - 拒む: 条件が成り立たなければ None
/// - 後: 直に読める所
///
/// 篩型で絞らない: 位置はどの値でも (並びを探すだけ)
#[flux_rs::spec(fn(&Block, usize, &[Value], Span) -> Option<Vector>)]
fn direct_vector(block: &Block, k: usize, src: &[Value], span: Span) -> Option<Vector> {
    let first = k.checked_sub(src.len())?;
    let mut xmm = None;
    let mut wide = None;
    for ((at, value), lane) in (first..k).zip(src.iter().copied()).zip(0u8..) {
        let Some(Node::Load(load)) = block.node(value) else { return None };
        if load.index() != at {
            return None;
        }
        match block.effects.get(at).copied()? {
            // 条件は腕の中で判定する (同じ種類を条件の有無で二度分けると Flux が内部の誤りで止まる、docs/flux.md)。
            Effect::XmmLoad { xmm: reg, lane: read } => {
                if read != lane || (xmm.is_some() && xmm != Some(reg)) {
                    return None;
                }
                xmm = Some(reg);
            }
            Effect::LoadLane { of, lane: read } => {
                if read != lane || (wide.is_some() && wide != Some(of)) {
                    return None;
                }
                wide = Some(of);
            }
            Effect::Load { .. } | Effect::LoadWide { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } | Effect::Mxcsr | Effect::X87Wait | Effect::X87(_) | Effect::XmmStore { .. } | Effect::Float(_) => return None,
        }
    }
    match (xmm, wide) {
        (Some(reg), None) => Some(Vector::Xmm(reg)),
        (None, Some(of)) => {
            let of_at = of.index();
            let whole = matches!(block.effects.get(of_at).copied(), Some(Effect::LoadWide { span: read, addr: _ }) if read == span);
            (whole && of_at.checked_add(1) == Some(first)).then_some(Vector::Scratch)
        }
        (Some(_), Some(_)) | (None, None) => None,
    }
}

/// 作用 `k` の計算の二つ目のオペランド (`size`、`low`・`high`) を直に読める半分: 倍精度はすぐ前の二つの作用が同じ
/// 半分の下位の欄と上位の欄の読み出し、単精度はすぐ前の作用が半分の下位の欄の読み出し (持ち上げが計算の命令の中で
/// 作る形)。読み出しと計算の間に作用が無いので、その間に半分は変わらない。
///
/// # 契約
/// - 拒む: 条件が成り立たなければ None
/// - 後: 直に読める半分
///
/// 篩型で絞らない: 位置はどの値でも (並びを探すだけ)
#[flux_rs::spec(fn(&Block, usize, Size, Value, Value) -> Option<usize>)]
fn direct_half(block: &Block, k: usize, size: Size, low: Value, high: Value) -> Option<usize> {
    let (low_at, half, lane) = xmm_read(block, low)?;
    let adjacent = match size {
        Size::Single => low_at.checked_add(1) == Some(k),
        Size::Double => xmm_read(block, high).is_some_and(|(high_at, high_half, high_lane)| {
            high_half == half && high_lane == lane.saturating_add(1) && low_at.checked_add(1) == Some(high_at) && high_at.checked_add(1) == Some(k)
        }),
    };
    (adjacent && lane & 1 == 0).then_some(half)
}

/// 作用 `k` が組の二つ目の XMM の欄の書き込みなら、組の一つ目の作用の番号と、二つの書き込みの値 (下位の欄から)。
///
/// # 契約
/// - 前: `paired` は作用ごとの組の一つ目の印 @caller
/// - 拒む: 作用 `k` が組の二つ目でなければ None
/// - 後: (組の一つ目の番号、一つ目の値、二つ目の値)
///
/// 篩型で絞らない: 位置はどの値でも (並びを探すだけ)
#[flux_rs::spec(fn(&Block, &[bool], usize) -> Option<(usize, Value, Value)>)]
fn pair_values(block: &Block, paired: &[bool], k: usize) -> Option<(usize, Value, Value)> {
    let first = k.checked_sub(1).filter(|first| paired.get(*first).copied().unwrap_or(false))?;
    let value = |at: usize| match block.effects.get(at).copied() {
        Some(Effect::XmmStore { value, xmm: _, lane: _ }) => Some(value),
        Some(Effect::Load { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } | Effect::Mxcsr | Effect::X87Wait | Effect::X87(_) | Effect::XmmLoad { .. } | Effect::Float(_)) | None => None,
    };
    Some((first, value(first)?, value(k)?))
}

/// 作用 `k` が組の二つ目の XMM の欄の書き込みで、組の二つの値が同じ広い読み出しの欄 2j・2j+1 で、広い読み出しから
/// `k` までの作用が欄の読み出しと XMM の欄の書き込みだけ (受け渡しの領域を書かない: 持ち上げが一つの命令の中で
/// 作る形) なら、受け渡しの領域の中の 8 バイトの位置 4 * 2j。
///
/// # 契約
/// - 前: `paired` は作用ごとの組の一つ目の印 @caller
/// - 拒む: 条件が成り立たなければ None
/// - 後: 受け渡しの領域の中の 8 バイトの位置
///
/// 篩型で絞らない: 位置はどの値でも (並びを探すだけ)
#[flux_rs::spec(fn(&Block, &[bool], usize) -> Option<u32>)]
fn wide_pair(block: &Block, paired: &[bool], k: usize) -> Option<u32> {
    let (_, low, high) = pair_values(block, paired, k)?;
    let lane_of = |value: Value| {
        let Some(Node::Load(at)) = block.node(value) else { return None };
        match block.effects.get(at.index()).copied()? {
            Effect::LoadLane { of, lane } => Some((of, lane)),
            Effect::Load { .. } | Effect::LoadWide { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } | Effect::Mxcsr | Effect::X87Wait | Effect::X87(_) | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Float(_) => None,
        }
    };
    let (of, low_lane) = lane_of(low)?;
    let (high_of, high_lane) = lane_of(high)?;
    let only_lanes = block.effects.get(of.index().checked_add(1)?..k.checked_add(1)?)?.iter().all(|effect| matches!(effect, Effect::LoadLane { .. } | Effect::XmmStore { .. }));
    (high_of == of && low_lane & 1 == 0 && high_lane == low_lane.saturating_add(1) && only_lanes).then(|| u32::from(low_lane).saturating_mul(4))
}

/// 作用 `k` が組の二つ目の XMM の欄の書き込みで、組の二つの値が一つの半分の下位と上位の欄の読み出しで、読み出しから
/// 組の一つ目までの作用が XMM の欄の読み書きだけで、その中にその半分への書き込みが無い (持ち上げが一つの移動の命令の
/// 中で作る形: 読み出しが全て先) なら、読む半分。読み出しから `k` までの間に半分は変わらない (組の一つ目は命令を作らない)。
///
/// # 契約
/// - 前: `paired` は作用ごとの組の一つ目の印 @caller
/// - 拒む: 条件が成り立たなければ None
/// - 後: 読む半分
///
/// 篩型で絞らない: 位置はどの値でも (並びを探すだけ)
#[flux_rs::spec(fn(&Block, &[bool], usize) -> Option<usize>)]
fn copy_pair(block: &Block, paired: &[bool], k: usize) -> Option<usize> {
    let (first, low, high) = pair_values(block, paired, k)?;
    let (low_at, source, low_lane) = xmm_read(block, low)?;
    let (high_at, high_half, high_lane) = xmm_read(block, high)?;
    if high_half != source || low_lane & 1 != 0 || high_lane != low_lane.saturating_add(1) {
        return None;
    }
    let between = block.effects.get(low_at.min(high_at).checked_add(1)?..first)?;
    between
        .iter()
        .all(|effect| match *effect {
            Effect::XmmLoad { .. } => true,
            Effect::XmmStore { xmm, lane, value: _ } => half(xmm, lane) != source,
            Effect::Load { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } | Effect::Mxcsr | Effect::X87Wait | Effect::X87(_) | Effect::Float(_) => false,
        })
        .then_some(source)
}

/// 作用 `k` が広い書き込みで、値が 8 バイトごとに一つの半分の下位と上位の欄の読み出しで、最初の読み出しから `k` までの
/// 作用が XMM の欄の読み出しだけなら、8 バイトごとの半分 (8 バイトの書き込みでは二つとも同じ半分)。
///
/// # 契約
/// - 拒む: 条件が成り立たなければ None
/// - 後: 8 バイトごとの半分
///
/// 篩型で絞らない: 位置はどの値でも (並びを探すだけ)
#[flux_rs::spec(fn(&Block, usize) -> Option<[usize; 2]>)]
fn halves_stored(block: &Block, k: usize) -> Option<[usize; 2]> {
    let Some(Effect::StoreWide { chunk, addr: _ }) = block.effects.get(k).copied() else { return None };
    let mut halves = [0usize; 2];
    let mut first = k;
    let lanes = chunk.lanes();
    for (slot, pair) in halves.iter_mut().zip(lanes.chunks(2)) {
        let [low, high] = pair else { return None };
        let (low_at, half, low_lane) = xmm_read(block, *low)?;
        let (high_at, high_half, high_lane) = xmm_read(block, *high)?;
        if high_half != half || low_lane & 1 != 0 || high_lane != low_lane.saturating_add(1) {
            return None;
        }
        *slot = half;
        first = first.min(low_at).min(high_at);
    }
    if lanes.len() == 2 {
        halves[1] = halves[0];
    }
    let between = block.effects.get(first.checked_add(1)?..k)?;
    between.iter().all(|effect| matches!(effect, Effect::XmmLoad { .. })).then_some(halves)
}

/// 作用 `k` か次の作用が、組の二つ目として `list` に印のある書き込みか (組の二つの値は直に読むので数えない)。
///
/// # 契約
/// - 後: list[k] か list[k + 1] が Some なら真
///
/// 篩型で絞らない: 位置はどの値でも (並びを調べるだけ)
#[flux_rs::spec(fn<T>(&[Option<T>], usize) -> bool)]
fn in_pair<T: Copy>(list: &[Option<T>], k: usize) -> bool {
    list.get(k).copied().flatten().is_some() || k.checked_add(1).and_then(|next| list.get(next)).copied().flatten().is_some()
}

/// ブロック `block` の XMM の局所変数を `first` から割り当てる。
///
/// # 契約
/// - 後: 読むか書く半分ごとに first から順に局所変数を割り当て、直に読む計算、値を作らない読み出し、組にする書き込みを決める。XMM も MM レジスタも触らないブロックでは何も割り当てず、作用ごとの並びは空 (確保しない)
///
/// 篩型で絞らない: 番号はどの値でも (割り当てを決めるだけ)
#[flux_rs::spec(fn(&Block, u32) -> Plan)]
pub(crate) fn plan(block: &Block, first: u32) -> Plan {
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
            *slot = Some(first.saturating_add(count));
            count = count.saturating_add(1);
        }
    }
    let direct: Vec<Option<usize>> = effects
        .iter()
        .enumerate()
        .map(|(k, effect)| match *effect {
            Effect::Float(Float::Scalar { size, low, high, op: _, dst: _ } | Float::ToInt { size, low, high, truncate: _ } | Float::Resize { from: size, low, high, dst: _ } | Float::CompareFlags { size, low, high, signaling: _, a: _ }) => direct_half(block, k, size, low, high),
            // シフトの量は 64 ビット。
            Effect::Float(Float::Shift { count: [low, high], op: _, lane: _, dst: _ }) => direct_half(block, k, Size::Double, low, high),
            Effect::Float(Float::FromInt { .. } | Float::FromInts { .. } | Float::Packed { .. } | Float::Vector { .. }) | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Load { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } | Effect::Mxcsr | Effect::X87Wait | Effect::X87(_) => None,
        })
        .collect();
    let vector: Vec<Option<Vector>> = effects
        .iter()
        .enumerate()
        .map(|(k, effect)| match *effect {
            Effect::Float(Float::Packed { src, op: _, size: _, dst: _ } | Float::Vector { src, op: _, dst: _ }) => direct_vector(block, k, &src, Span::Sixteen),
            Effect::X87(step) if matches!(step.op, Unit::Mmx(_)) => direct_vector(block, k, &step.src, Span::Eight),
            Effect::Float(Float::Scalar { .. } | Float::FromInt { .. } | Float::FromInts { .. } | Float::ToInt { .. } | Float::Resize { .. } | Float::CompareFlags { .. } | Float::Shift { .. }) | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Load { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } | Effect::Mxcsr | Effect::X87Wait | Effect::X87(_) => None,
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
    let vector_first = first.saturating_add(count);
    for (xmm, slot) in vectors.iter_mut().enumerate() {
        if packed & 1u8.checked_shl(u32::try_from(xmm).unwrap_or(8)).unwrap_or(0) != 0 {
            *slot = Some(vector_first.saturating_add(vector_count));
            vector_count = vector_count.saturating_add(1);
        }
    }
    let work = (packed != 0).then(|| vector_first.saturating_add(vector_count));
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
        step.after.values().for_each(&mut count_use);
        step.lazy.iter().flat_map(|lazy| lazy.values()).for_each(&mut count_use);
    }
    let silent = effects
        .iter()
        .enumerate()
        .map(|(k, effect)| {
            matches!(effect, Effect::XmmLoad { .. } | Effect::LoadLane { .. })
                && EffectId::at(k).and_then(|k| block.nodes.iter().position(|node| *node == Node::Load(k))).is_none_or(|at| uses.get(at).copied().unwrap_or(0) == 0)
        })
        .collect();
    Plan { locals, written, direct, silent, paired, wide, store_halves, copy, vector, vectors, work, count, vector_count }
}

impl super::Tier<'_> {
    /// 半分 `half` の局所変数。
    ///
    /// # 契約
    /// - 前: 半分 `half` はブロックが読むか書く @caller
    /// - 後: 半分の局所変数の番号 (割り当てが無ければ u32::MAX: 検証が module を拒む)
    ///
    /// 篩型で絞らない: 番号はどの値でも (命令を書くか調べるだけ)
    #[flux_rs::spec(fn(&Self, usize) -> u32)]
    pub(super) fn half_local(&self, half: usize) -> u32 {
        self.xmm.locals.get(half).copied().flatten().unwrap_or(u32::MAX)
    }

    /// 入口で、読むか書く半分を状態の記憶から局所変数へ読む。
    ///
    /// # 契約
    /// - 後: 割り当てた半分ごとに、記憶の XMM の欄 2h・2h+1 の 8 バイトを局所変数へ読む命令を足す
    /// - 変える: self
    pub(super) fn load_halves(&mut self) {
        if self.xmm.count == 0 {
            return;
        }
        for (half, local) in self.xmm.locals.into_iter().enumerate() {
            if let Some(local) = local {
                self.konst(0);
                self.op(wasm_encoder::Instruction::I64Load(crate::emit::at(half_offset(half), 3)));
                self.op(wasm_encoder::Instruction::LocalSet(local));
            }
        }
    }

    /// 抜ける前に、書いた半分 (`xmm_dirty`) を局所変数から状態の記憶へ書く。v128 の写しが新しい XMM
    /// (`vec_stale`) の半分は写しから取り出して書く (抜け道の中だけで、局所変数は変えない)。
    ///
    /// # 契約
    /// - 後: xmm_dirty の半分ごとに、局所変数 (vec_stale の XMM なら写しの 64 ビットの欄) を記憶の XMM の欄 2h・2h+1 へ書く命令を足す
    /// - 変える: self
    pub(super) fn flush_halves(&mut self) {
        use wasm_encoder::Instruction;
        if self.xmm_dirty == 0 {
            return;
        }
        for (half, local) in self.xmm.locals.into_iter().enumerate() {
            if let Some(local) = local
                && self.xmm_dirty & bit(half) != 0
            {
                self.konst(0);
                match self.stale_vector(half) {
                    Some(vector) => {
                        self.op(Instruction::LocalGet(vector));
                        self.op(Instruction::I64x2ExtractLane(u8::from(half & 1 != 0)));
                    }
                    None => self.op(Instruction::LocalGet(local)),
                }
                self.op(Instruction::I64Store(crate::emit::at(half_offset(half), 3)));
            }
        }
    }

    /// 半分 `half` の XMM の v128 の写しが半分の局所変数より新しければ、写しの局所変数。
    ///
    /// # 契約
    /// - 拒む: 写しが新しくなければ None
    /// - 後: vec_stale の XMM の写しの局所変数
    ///
    /// 篩型で絞らない: 番号はどの値でも (命令を書くか調べるだけ)
    #[flux_rs::spec(fn(&Self, usize) -> Option<u32>)]
    fn stale_vector(&self, half: usize) -> Option<u32> {
        let xmm = half >> 1;
        let stale = self.vec_stale & 1u8.checked_shl(u32::try_from(xmm).unwrap_or(8)).unwrap_or(0) != 0;
        if stale { self.xmm.vectors.get(xmm).copied().flatten() } else { None }
    }

    /// 作用 `k` (パックの計算でない) が読むか書く半分のビット: XMM の欄の読み書き・スカラーの計算の書く半分と直に読む
    /// 半分・半分から書く広い書き込みの半分・丸ごと写す半分。パックの計算は v128 の写しを使うので 0、量を読むシフトは量の半分だけ。
    ///
    /// # 契約
    /// - 後: 作用 `k` の本体が局所変数を読むか書く半分のビット
    ///
    /// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
    #[flux_rs::spec(fn(&Self, u32, Effect) -> u16)]
    fn halves_used(&self, k: u32, effect: Effect) -> u16 {
        let at = usize::try_from(k).unwrap_or(usize::MAX);
        let listed = |list: &[Option<usize>]| list.get(at).copied().flatten().map_or(0, bit);
        let stored = self.xmm.store_halves.get(at).copied().flatten().map_or(0, |[low, high]| bit(low) | bit(high));
        match effect {
            Effect::Float(Float::Packed { .. } | Float::Vector { .. }) => 0,
            // シフトの書く XMM は写しを使い、量は直に読む半分から読む。
            Effect::Float(Float::Shift { .. }) => listed(&self.xmm.direct),
            Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Float(Float::Scalar { .. } | Float::FromInt { .. } | Float::FromInts { .. } | Float::ToInt { .. } | Float::Resize { .. } | Float::CompareFlags { .. }) | Effect::Load { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } | Effect::Mxcsr | Effect::X87Wait | Effect::X87(_) => {
                reads(effect) | writes(effect) | listed(&self.xmm.direct) | listed(&self.xmm.copy) | stored
            }
        }
    }

    /// 作用 `k` の前に、その作用が使う半分の XMM で v128 の写しの方が新しいものを、写しから半分の局所変数へ戻す
    /// (本筋で、どの道でも通る所に置く)。
    ///
    /// # 契約
    /// - 後: halves_used の半分を含む vec_stale の XMM ごとに、写しの二つの 64 ビットの欄を半分の局所変数へ置く命令を足し、vec_stale から除く (写しは新しいまま)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (命令を書くか調べるだけ)
    #[flux_rs::spec(fn(&mut Self, u32, Effect) -> ())]
    pub(super) fn settle_halves(&mut self, k: u32, effect: Effect) {
        if self.vec_stale == 0 {
            return;
        }
        let used = self.halves_used(k, effect);
        self.settle_mask(used);
    }

    /// 半分のビット `used` を含む vec_stale の XMM を、写しから半分の局所変数へ戻す (`u16::MAX` なら全て)。
    ///
    /// # 契約
    /// - 後: 該当する XMM ごとに写しの二つの欄を半分の局所変数へ置く命令を足し、vec_stale から除く
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (命令を書くか調べるだけ)
    #[flux_rs::spec(fn(&mut Self, u16) -> ())]
    pub(super) fn settle_mask(&mut self, used: u16) {
        use wasm_encoder::Instruction;
        for xmm in 0u8..8 {
            let mark = 1u8 << xmm;
            if self.vec_stale & mark == 0 || used & both(xmm) == 0 {
                continue;
            }
            let vector = self.xmm.vectors.get(usize::from(xmm)).copied().flatten().unwrap_or(u32::MAX);
            for (lane, index) in [(0u8, 0u8), (2, 1)] {
                self.op(Instruction::LocalGet(vector));
                self.op(Instruction::I64x2ExtractLane(index));
                self.op(Instruction::LocalSet(self.half_local(half(xmm, lane))));
            }
            self.vec_stale &= !mark;
        }
    }

    /// XMM の欄の読み出し (作用 `k`): 半分の局所変数から欄を取り出す。値を直に読む計算と組だけが使うなら何も作らない
    /// ([`Plan::silent`])。
    ///
    /// # 契約
    /// - 後: 作用が silent でなければ、半分の局所変数の欄 `lane` を作用 `k` の値にする命令を足す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (命令を書くか調べるだけ)
    #[flux_rs::spec(fn(&mut Self, u32, u8, u8) -> ())]
    pub(super) fn xmm_load(&mut self, k: u32, xmm: u8, lane: u8) {
        use wasm_encoder::Instruction;
        if self.xmm.silent.get(usize::try_from(k).unwrap_or(usize::MAX)).copied().unwrap_or(false) {
            return;
        }
        self.op(Instruction::LocalGet(self.half_local(half(xmm, lane))));
        if lane & 1 != 0 {
            self.op(Instruction::I64Const(32));
            self.op(Instruction::I64ShrU);
        }
        self.op(Instruction::I32WrapI64);
        self.yielded(k);
    }

    /// XMM の欄の書き込み (作用 `k`)。組の一つ目は何も作らず、二つ目が二つの値で半分を一度に書く ([`Plan::paired`])。
    /// 組の二つの値が受け渡しの領域の 8 バイトなら、そこから直に読む ([`Plan::wide`])。
    ///
    /// # 契約
    /// - 前: 値 `value` (組の二つ目なら一つ目の値も) は計算してある @caller
    /// - 後: 半分の局所変数の欄を値にする命令を足し (組の一つ目は何も足さない)、半分を書いたと記す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (命令を書くか調べるだけ)
    #[flux_rs::spec(fn(&mut Self, u32, u8, u8, Value) -> ())]
    pub(super) fn xmm_store(&mut self, k: u32, xmm: u8, lane: u8, value: Value) {
        use wasm_encoder::Instruction;
        let at = usize::try_from(k).unwrap_or(usize::MAX);
        let paired = |at: usize| self.xmm.paired.get(at).copied().unwrap_or(false);
        let half = half(xmm, lane);
        // 組の二つ目なら一つ目の値 (下位の欄)。
        let first = at.checked_sub(1).filter(|before| paired(*before)).and_then(|before| match self.block.effects.get(before).copied() {
            Some(Effect::XmmStore { value, xmm: _, lane: _ }) => Some(value),
            Some(Effect::Load { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } | Effect::Mxcsr | Effect::X87Wait | Effect::X87(_) | Effect::XmmLoad { .. } | Effect::Float(_)) | None => None,
        });
        if let Some(offset) = self.xmm.wide.get(at).copied().flatten() {
            self.konst(0);
            self.op(Instruction::I64Load(crate::fast::at_scratch(offset)));
            self.op(Instruction::LocalSet(self.half_local(half)));
            self.wrote_half(half, None);
        } else if let Some(source) = self.xmm.copy.get(at).copied().flatten() {
            // 半分を丸ごと写す (値の種類も同じ)。
            let known = self.xmm_known.get(source).copied().flatten().map(|size| ScalarFact { size, from_i32: self.xmm_from_i32(source) });
            self.op(Instruction::LocalGet(self.half_local(source)));
            self.op(Instruction::LocalSet(self.half_local(half)));
            self.wrote_half(half, known);
        } else if !paired(at) {
            match (first, lane & 1 == 0) {
                (Some(low), _) => self.store_half(half, Some(low), Some(value)),
                (None, true) => self.store_half(half, Some(value), None),
                (None, false) => self.store_half(half, None, Some(value)),
            }
        }
    }

    /// 半分 `half` の下位の欄を `low` に、上位の欄を `high` にする (None の欄は今の値のまま)。書いた値の種類は分からなく
    /// なる。
    ///
    /// # 契約
    /// - 前: 値 `low`・`high` は計算してある @caller
    /// - 後: 半分の局所変数の Some の欄を値で置き換える命令を足し、半分を書いたと記す (種類は分からない)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (命令を書くか調べるだけ)
    #[flux_rs::spec(fn(&mut Self, usize, Option<Value>, Option<Value>) -> ())]
    pub(super) fn store_half(&mut self, half: usize, low: Option<Value>, high: Option<Value>) {
        use wasm_encoder::Instruction;
        let local = self.half_local(half);
        let konst = |value: Option<Value>| match value.and_then(|value| self.block.node(value)) {
            Some(Node::Const(k)) => Some(u64::from(k)),
            Some(Node::Input(_) | Node::Load(_) | Node::Bin(..) | Node::Un(..) | Node::Select(..) | Node::Wide(..)) | None => None,
        };
        match (low, high, konst(low), konst(high)) {
            (Some(_), Some(_), Some(low), Some(high)) => self.op(Instruction::I64Const((high.checked_shl(32).unwrap_or(0) | low).cast_signed())),
            (Some(low), Some(high), _, high_const) => {
                self.lane_bits(low, false);
                if high_const != Some(0) {
                    self.lane_bits(high, true);
                    self.op(Instruction::I64Or);
                }
            }
            (Some(low), None, _, _) => self.merge_lane(local, low, false),
            (None, Some(high), _, _) => self.merge_lane(local, high, true),
            (None, None, _, _) => return,
        }
        self.op(Instruction::LocalSet(local));
        self.wrote_half(half, None);
    }

    /// 値 `value` を i64 にして積む (`upper` なら上位の欄の位置へずらす)。
    ///
    /// # 契約
    /// - 前: 値 `value` は計算してある @caller
    /// - 後: 値を 0 で広げた i64 (upper なら 32 ビット左へずらした値) を積む命令を足す
    /// - 変える: self
    fn lane_bits(&mut self, value: Value, upper: bool) {
        use wasm_encoder::Instruction;
        self.value(value);
        self.op(Instruction::I64ExtendI32U);
        if upper {
            self.op(Instruction::I64Const(32));
            self.op(Instruction::I64Shl);
        }
    }

    /// 半分の局所変数 `local` の一つの欄 (`upper` なら上位) を値 `value` に置き換えた i64 を積む。
    ///
    /// # 契約
    /// - 前: 値 `value` は計算してある @caller
    /// - 後: 局所変数のもう一方の欄を残し、欄を値にした i64 を積む命令を足す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (命令を書くか調べるだけ)
    #[flux_rs::spec(fn(&mut Self, u32, Value, bool) -> ())]
    fn merge_lane(&mut self, local: u32, value: Value, upper: bool) {
        use wasm_encoder::Instruction;
        self.op(Instruction::LocalGet(local));
        self.op(Instruction::I64Const(if upper { LOW_LANE } else { HIGH_LANE }.cast_signed()));
        self.op(Instruction::I64And);
        self.lane_bits(value, upper);
        self.op(Instruction::I64Or);
    }

    /// 半分 `half` の値が符号付き i32 から作られたと分かっているか。精度を変えて読むとき、この由来は使わない。
    ///
    /// # 契約
    /// - 後: i32 由来の印があれば真
    ///
    /// 篩型で絞らない: 番号はどの値でも (命令を書くか調べるだけ)
    #[flux_rs::spec(fn(&Self, usize) -> bool)]
    pub(super) fn xmm_from_i32(&self, half: usize) -> bool {
        self.xmm_i32_origin & bit(half) != 0
    }

    /// 半分 `half` に入れた値の精度と由来を一緒に記す。パックの写しにだけ書いた場合にも使う。
    ///
    /// # 契約
    /// - 前: `fact` は書いた値の精度と由来を表す @caller
    /// - 後: xmm_known[half] は fact の精度 (未知なら None)、由来の印は i32 由来のときだけ立つ
    /// - 変える: self.xmm_known, self.xmm_i32_origin
    ///
    /// 篩型で絞らない: 番号はどの値でも (命令を書くか調べるだけ)
    #[flux_rs::spec(fn(&mut Self, usize, Option<ScalarFact>) -> ())]
    pub(super) fn set_xmm_fact(&mut self, half: usize, fact: Option<ScalarFact>) {
        if let Some(slot) = self.xmm_known.get_mut(half) {
            *slot = fact.map(|fact| fact.size);
            let mark = bit(half);
            if fact.is_some_and(|fact| fact.from_i32) {
                self.xmm_i32_origin |= mark;
            } else {
                self.xmm_i32_origin &= !mark;
            }
        }
    }

    /// 半分 `half` を書いたと記す (以後の抜け道が書き戻す)。分かっていた値の種類は `known` にする。
    ///
    /// # 契約
    /// - 後: xmm_dirty に half を足し、半分の精度と由来を known の通りにし、XMM の v128 の写しを古いと記して全ての欄の種類を消す
    /// - 変える: self.xmm_dirty, self.xmm_known, self.xmm_i32_origin, self.vec_valid, self.vec_known
    ///
    /// 篩型で絞らない: 番号はどの値でも (命令を書くか調べるだけ)
    #[flux_rs::spec(fn(&mut Self, usize, Option<ScalarFact>) -> ())]
    pub(super) fn wrote_half(&mut self, half: usize, known: Option<ScalarFact>) {
        self.xmm_dirty |= bit(half);
        self.set_xmm_fact(half, known);
        // XMM の v128 の写しは古くなり、全ての欄の種類も分からなくなる (パックの計算は書いた後で記し直す)。
        let xmm = half >> 1;
        self.vec_valid &= !1u8.checked_shl(u32::try_from(xmm).unwrap_or(8)).unwrap_or(0);
        if let Some(slot) = self.vec_known.get_mut(xmm) {
            *slot = None;
        }
    }
}

/// 半分の下位の欄と上位の欄のビット。
pub(crate) const LOW_LANE: u64 = 0xFFFF_FFFF;
pub(crate) const HIGH_LANE: u64 = !LOW_LANE;

/// 半分 `half` の状態の記憶の位置。
///
/// # 契約
/// - 後: XMM half/2 の欄 (half%2)*2 の位置
///
/// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
#[flux_rs::spec(fn(usize) -> u32)]
fn half_offset(half: usize) -> u32 {
    let xmm = u8::try_from(half >> 1).unwrap_or(0);
    let lane = if half & 1 == 0 { 0 } else { 2 };
    crate::abi::xmm_lane(xmm, lane)
}
