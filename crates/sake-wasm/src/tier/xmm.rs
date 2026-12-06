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
use sake_ssa::ir::{Block, Effect, Float, Node, Value};

/// 半分の数 (XMM 8 つの二つずつ)。
pub(crate) const HALVES: usize = 16;

/// 半分の番号: XMM `xmm` の欄 `lane` を含む半分。
///
/// # 契約
/// - 前: なし
/// - 後: xmm * 2 + lane / 2 (xmm は 0..8、lane は 0..4 に丸める)
pub(crate) fn half(xmm: u8, lane: u8) -> usize {
    usize::from(xmm & 7).saturating_mul(2).saturating_add(usize::from((lane & 3) >> 1))
}

/// 半分 `half` のビット (半分の集まりの中の位置)。
///
/// # 契約
/// - 前: なし
/// - 後: 1 << half (16 以上なら 0)
pub(crate) fn bit(half: usize) -> u16 {
    u32::try_from(half).ok().and_then(|half| 1u16.checked_shl(half)).unwrap_or(0)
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
    /// 局所変数の数。
    pub(crate) count: u32,
}

/// 作用 `effect` が書く半分。
///
/// # 契約
/// - 前: なし
/// - 拒む: XMM を書かない作用 (整数への変換を含む) なら None
/// - 後: XMM の欄の書き込みはその欄の半分、計算 (整数への変換を除く) は書く XMM の下位の半分
fn writes(effect: Effect) -> Option<usize> {
    match effect {
        Effect::XmmStore { xmm, lane, value: _ } => Some(half(xmm, lane)),
        Effect::Float(Float::Scalar { dst, op: _, size: _, low: _, high: _ } | Float::FromInt { dst, size: _, value: _ }) => Some(half(dst, 0)),
        Effect::Float(Float::ToInt { .. }) | Effect::XmmLoad { .. } | Effect::Load { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } => None,
    }
}

/// 作用 `effect` が読む半分。
///
/// # 契約
/// - 前: なし
/// - 拒む: XMM の半分を読まない作用 (整数への変換を含む) なら None
/// - 後: XMM の欄の読み出しと書き込み (書かない欄を残す) はその欄の半分、計算 (整数への変換を除く) は書く XMM の下位の半分
fn reads(effect: Effect) -> Option<usize> {
    match effect {
        Effect::XmmLoad { xmm, lane } | Effect::XmmStore { xmm, lane, value: _ } => Some(half(xmm, lane)),
        Effect::Float(Float::Scalar { dst, op: _, size: _, low: _, high: _ } | Float::FromInt { dst, size: _, value: _ }) => Some(half(dst, 0)),
        Effect::Float(Float::ToInt { .. }) | Effect::Load { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } => None,
    }
}

/// 値 `value` が XMM の欄の読み出しの値なら、その作用の番号と半分と欄。
///
/// # 契約
/// - 前: なし
/// - 拒む: 値が XMM の欄の読み出しの値でなければ None
/// - 後: 値が Node::Load(k) で作用 k が XmmLoad なら (k, 半分, 欄)
fn xmm_read(block: &Block, value: Value) -> Option<(usize, usize, u8)> {
    let Some(Node::Load(k)) = block.node(value) else { return None };
    let k = usize::try_from(k).ok()?;
    match block.effects.get(k).copied()? {
        Effect::XmmLoad { xmm, lane } => Some((k, half(xmm, lane), lane & 3)),
        Effect::Load { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } | Effect::XmmStore { .. } | Effect::Float(_) => None,
    }
}

/// 作用 `k` の計算の二つ目のオペランド (`size`、`low`・`high`) を直に読める半分: 倍精度はすぐ前の二つの作用が同じ
/// 半分の下位の欄と上位の欄の読み出し、単精度はすぐ前の作用が半分の下位の欄の読み出し (持ち上げが計算の命令の中で
/// 作る形)。読み出しと計算の間に作用が無いので、その間に半分は変わらない。
///
/// # 契約
/// - 前: なし
/// - 拒む: 条件が成り立たなければ None
/// - 後: 直に読める半分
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

/// 作用 `k` が組の二つ目の XMM の欄の書き込みで、組の二つの値が同じ広い読み出しの欄 2j・2j+1 で、広い読み出しから
/// `k` までの作用が欄の読み出しと XMM の欄の書き込みだけ (受け渡しの領域を書かない: 持ち上げが一つの命令の中で
/// 作る形) なら、受け渡しの領域の中の 8 バイトの位置 4 * 2j。
///
/// # 契約
/// - 前: `paired` は作用ごとの組の一つ目の印 @caller
/// - 拒む: 条件が成り立たなければ None
/// - 後: 受け渡しの領域の中の 8 バイトの位置
fn wide_pair(block: &Block, paired: &[bool], k: usize) -> Option<u32> {
    let first = k.checked_sub(1).filter(|first| paired.get(*first).copied().unwrap_or(false))?;
    let value = |at: usize| match block.effects.get(at).copied() {
        Some(Effect::XmmStore { value, xmm: _, lane: _ }) => Some(value),
        Some(Effect::Load { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } | Effect::XmmLoad { .. } | Effect::Float(_)) | None => None,
    };
    let lane_of = |value: Value| {
        let Some(Node::Load(at)) = block.node(value) else { return None };
        match block.effects.get(usize::try_from(at).ok()?).copied()? {
            Effect::LoadLane { of, lane } => Some((of, lane)),
            Effect::Load { .. } | Effect::LoadWide { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Float(_) => None,
        }
    };
    let (of, low_lane) = lane_of(value(first)?)?;
    let (high_of, high_lane) = lane_of(value(k)?)?;
    let only_lanes = block.effects.get(usize::try_from(of).ok()?.checked_add(1)?..=k)?.iter().all(|effect| matches!(effect, Effect::LoadLane { .. } | Effect::XmmStore { .. }));
    (high_of == of && low_lane & 1 == 0 && high_lane == low_lane.saturating_add(1) && only_lanes).then(|| u32::from(low_lane).saturating_mul(4))
}

/// 作用 `k` が広い書き込みで、値が 8 バイトごとに一つの半分の下位と上位の欄の読み出しで、最初の読み出しから `k` までの
/// 作用が XMM の欄の読み出しだけなら、8 バイトごとの半分 (8 バイトの書き込みでは二つとも同じ半分)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 条件が成り立たなければ None
/// - 後: 8 バイトごとの半分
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

/// ブロック `block` の XMM の局所変数を `first` から割り当てる。
///
/// # 契約
/// - 前: なし
/// - 後: 読むか書く半分ごとに first から順に局所変数を割り当て、直に読む計算、値を作らない読み出し、組にする書き込みを決める。XMM を触らないブロックでは何も割り当てず、作用ごとの並びは空 (確保しない)
pub(crate) fn plan(block: &Block, first: u32) -> Plan {
    let effects = &block.effects;
    // XMM を触らないブロック (ほとんど全て) は何も割り当てず、作用ごとの並びも作らない (確保しない)。
    if !effects.iter().any(|effect| effect.touches_xmm()) {
        return Plan { locals: [None; HALVES], written: 0, direct: Vec::new(), silent: Vec::new(), paired: Vec::new(), wide: Vec::new(), store_halves: Vec::new(), count: 0 };
    }
    let mut touched = 0u16;
    let mut written = 0u16;
    for effect in effects {
        for half in [reads(*effect), writes(*effect)].into_iter().flatten() {
            touched |= bit(half);
        }
        if let Some(half) = writes(*effect) {
            written |= bit(half);
        }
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
            Effect::Float(Float::Scalar { size, low, high, op: _, dst: _ } | Float::ToInt { size, low, high, truncate: _ }) => direct_half(block, k, size, low, high),
            Effect::Float(Float::FromInt { .. }) | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Load { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } => None,
        })
        .collect();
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
    for (k, (effect, direct)) in effects.iter().zip(&direct).enumerate() {
        let fused_pair = wide.get(k).copied().flatten().is_some() || k.checked_add(1).and_then(|next| wide.get(next)).copied().flatten().is_some();
        match (*effect, store_halves.get(k).copied().flatten()) {
            // 半分から書く広い書き込みは番地だけを使う。
            (Effect::StoreWide { addr, chunk: _ }, Some(_)) => count_use(addr),
            _ if direct.is_none() && !fused_pair => effect.operands().for_each(&mut count_use),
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
                && u32::try_from(k).ok().and_then(|k| block.nodes.iter().position(|node| *node == Node::Load(k))).is_none_or(|at| uses.get(at).copied().unwrap_or(0) == 0)
        })
        .collect();
    Plan { locals, written, direct, silent, paired, wide, store_halves, count }
}

impl super::Tier<'_> {
    /// 半分 `half` の局所変数。
    ///
    /// # 契約
    /// - 前: 半分 `half` はブロックが読むか書く @caller
    /// - 後: 半分の局所変数の番号 (割り当てが無ければ u32::MAX: 検証が module を拒む)
    pub(super) fn half_local(&self, half: usize) -> u32 {
        self.xmm.locals.get(half).copied().flatten().unwrap_or(u32::MAX)
    }

    /// 入口で、読むか書く半分を状態の記憶から局所変数へ読む。
    ///
    /// # 契約
    /// - 前: なし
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

    /// 抜ける前に、書いた半分 (`xmm_dirty`) を局所変数から状態の記憶へ書く。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: xmm_dirty の半分ごとに、局所変数を記憶の XMM の欄 2h・2h+1 へ書く命令を足す
    /// - 変える: self
    pub(super) fn flush_halves(&mut self) {
        if self.xmm_dirty == 0 {
            return;
        }
        for (half, local) in self.xmm.locals.into_iter().enumerate() {
            if let Some(local) = local
                && self.xmm_dirty & bit(half) != 0
            {
                self.konst(0);
                self.op(wasm_encoder::Instruction::LocalGet(local));
                self.op(wasm_encoder::Instruction::I64Store(crate::emit::at(half_offset(half), 3)));
            }
        }
    }

    /// XMM の欄の読み出し (作用 `k`): 半分の局所変数から欄を取り出す。値を直に読む計算と組だけが使うなら何も作らない
    /// ([`Plan::silent`])。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 作用が silent でなければ、半分の局所変数の欄 `lane` を作用 `k` の値にする命令を足す
    /// - 変える: self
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
    pub(super) fn xmm_store(&mut self, k: u32, xmm: u8, lane: u8, value: Value) {
        use wasm_encoder::Instruction;
        let at = usize::try_from(k).unwrap_or(usize::MAX);
        let paired = |at: usize| self.xmm.paired.get(at).copied().unwrap_or(false);
        let half = half(xmm, lane);
        // 組の二つ目なら一つ目の値 (下位の欄)。
        let first = at.checked_sub(1).filter(|before| paired(*before)).and_then(|before| match self.block.effects.get(before).copied() {
            Some(Effect::XmmStore { value, xmm: _, lane: _ }) => Some(value),
            Some(Effect::Load { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } | Effect::XmmLoad { .. } | Effect::Float(_)) | None => None,
        });
        if let Some(offset) = self.xmm.wide.get(at).copied().flatten() {
            self.konst(0);
            self.op(Instruction::I64Load(crate::fast::at_scratch(offset)));
            self.op(Instruction::LocalSet(self.half_local(half)));
            self.wrote_half(half, None);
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
    fn merge_lane(&mut self, local: u32, value: Value, upper: bool) {
        use wasm_encoder::Instruction;
        self.op(Instruction::LocalGet(local));
        self.op(Instruction::I64Const(if upper { LOW_LANE } else { HIGH_LANE }.cast_signed()));
        self.op(Instruction::I64And);
        self.lane_bits(value, upper);
        self.op(Instruction::I64Or);
    }

    /// 半分 `half` を書いたと記す (以後の抜け道が書き戻す)。分かっていた値の種類は `known` にする。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: xmm_dirty に half を足し、xmm_known[half] を known にする
    /// - 変える: self.xmm_dirty, self.xmm_known
    pub(super) fn wrote_half(&mut self, half: usize, known: Option<Size>) {
        self.xmm_dirty |= bit(half);
        if let Some(slot) = self.xmm_known.get_mut(half) {
            *slot = known;
        }
    }
}

/// 半分の下位の欄と上位の欄のビット。
pub(crate) const LOW_LANE: u64 = 0xFFFF_FFFF;
pub(crate) const HIGH_LANE: u64 = !LOW_LANE;

/// 半分 `half` の状態の記憶の位置。
///
/// # 契約
/// - 前: なし
/// - 後: XMM half/2 の欄 (half%2)*2 の位置
fn half_offset(half: usize) -> u32 {
    let xmm = u8::try_from(half >> 1).unwrap_or(0);
    let lane = if half & 1 == 0 { 0 } else { 2 };
    crate::abi::xmm_lane(xmm, lane)
}
