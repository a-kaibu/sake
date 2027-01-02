//! まとめて動かせる組を見つける。

use sake_cpu::ieee::Size;
use sake_num::{Absent, OrAbsent as _};
use sake_ssa::ir::{Block, Effect, Node, Span, Value};
use super::{Vector, half};

/// 値 `value` が XMM の欄の読み出しの値なら、その作用の番号と半分と欄。
pub(super) fn xmm_read(block: &Block, value: Value) -> Option<(usize, usize, u8)> {
    let Some(Node::Load(k)) = block.node(value) else { return None };
    let k = k.index();
    match block.effect(k)? {
        Effect::XmmLoad { xmm, lane } => Some((k, half(xmm, lane), lane & 3)),
        Effect::Load { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } | Effect::Mxcsr | Effect::X87Wait | Effect::X87(_) | Effect::XmmStore { .. } | Effect::Float(_) => None,
    }
}

/// 作用 `k` のパックの計算 (欄は四つ) か MMX の計算 (欄は二つ) の二つ目のオペランド `src` を直に読める所: すぐ前の作用が
/// 一つの XMM の欄の 0 からの読み出しならその XMM、大きさ `span` の広い読み出し (その一つ前の作用) の欄の 0 からの読み出しなら受け渡しの
/// 領域 (持ち上げが計算の命令の中で作る形)。読み出しと計算の間に作用が無いので、その間に XMM も受け渡しの領域も
/// 変わらない。
pub(super) fn direct_vector(block: &Block, k: usize, src: &[Value], span: Span) -> Option<Vector> {
    let first = k.checked_sub(src.len())?;
    let mut xmm = None;
    let mut wide = None;
    for ((at, value), lane) in (first..k).zip(src.iter().copied()).zip(0u8..) {
        let Some(Node::Load(load)) = block.node(value) else { return None };
        if load.index() != at {
            return None;
        }
        match block.effect(at)? {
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
            let whole = matches!(block.effect(of_at), Some(Effect::LoadWide { span: read, addr: _ }) if read == span);
            (whole && of_at.checked_add(1) == Some(first)).then_some(Vector::Scratch)
        }
        (Some(_), Some(_)) | (None, None) => None,
    }
}

/// 作用 `k` の計算の二つ目のオペランド (`size`、`low`・`high`) を直に読める半分: 倍精度はすぐ前の二つの作用が同じ
/// 半分の下位の欄と上位の欄の読み出し、単精度はすぐ前の作用が半分の下位の欄の読み出し (持ち上げが計算の命令の中で
/// 作る形)。読み出しと計算の間に作用が無いので、その間に半分は変わらない。
pub(super) fn direct_half(block: &Block, k: usize, size: Size, low: Value, high: Value) -> Option<usize> {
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
pub(super) fn pair_values(block: &Block, paired: &[bool], k: usize) -> Option<(usize, Value, Value)> {
    let first = k.checked_sub(1).filter(|first| paired.get(*first).copied().absent(Absent::PastEnd, false))?;
    let value = |at: usize| match block.effect(at) {
        Some(Effect::XmmStore { value, xmm: _, lane: _ }) => Some(value),
        Some(Effect::Load { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } | Effect::Mxcsr | Effect::X87Wait | Effect::X87(_) | Effect::XmmLoad { .. } | Effect::Float(_)) | None => None,
    };
    Some((first, value(first)?, value(k)?))
}

/// 作用 `k` が組の二つ目の XMM の欄の書き込みで、組の二つの値が同じ広い読み出しの欄 2j・2j+1 で、広い読み出しから
/// `k` までの作用が欄の読み出しと XMM の欄の書き込みだけ (受け渡しの領域を書かない: 持ち上げが一つの命令の中で
/// 作る形) なら、受け渡しの領域の中の 8 バイトの位置 4 * 2j。
pub(super) fn wide_pair(block: &Block, paired: &[bool], k: usize) -> Option<u32> {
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
pub(super) fn copy_pair(block: &Block, paired: &[bool], k: usize) -> Option<usize> {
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
            // メモリの読み書きは XMM を変えない (写しの値は読み出し時と同じまま)。
            Effect::XmmLoad { .. } | Effect::Load { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Mxcsr => true,
            Effect::XmmStore { xmm, lane, value: _ } => half(xmm, lane) != source,
            Effect::Trap { .. } | Effect::X87Wait | Effect::X87(_) | Effect::Float(_) => false,
        })
        .then_some(source)
}

/// 作用 `k` が広い書き込みで、値が 8 バイトごとに一つの半分の下位と上位の欄の読み出しで、最初の読み出しから `k` までの
/// 作用が XMM の欄の読み出しだけなら、8 バイトごとの半分 (8 バイトの書き込みでは二つとも同じ半分)。
pub(super) fn halves_stored(block: &Block, k: usize) -> Option<[usize; 2]> {
    let Some(Effect::StoreWide { chunk, addr: _ }) = block.effect(k) else { return None };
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
pub(super) fn in_pair<T: Copy>(list: &[Option<T>], k: usize) -> bool {
    list.get(k).copied().flatten().is_some() || k.checked_add(1).and_then(|next| list.get(next)).copied().flatten().is_some()
}
