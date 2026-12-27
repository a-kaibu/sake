//! FlashWindow の、ウィンドウごとの状態と呼び出しの結果。
//!
//! Windows 実機 (guest/flashw.golden) で、活性と非活性のウィンドウへの呼び出しの並びから測った。状態は呼び出しのたびに進み、
//! どの並びでも三回で始めに戻る。活性のウィンドウと非活性のウィンドウは、戻り値と描く枠が違う所がある。

#[cfg(test)]
mod tests;

use sake_save::Save;

/// ウィンドウの点滅の状態。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum Phase {
    /// 始め (一度も呼んでいないか、三回目の呼び出しの後)。
    #[default]
    #[save(1)]
    Start,
    /// 始めで点けた後。
    #[save(2)]
    Lit,
    /// 始めで消した後。
    #[save(3)]
    Doused,
    /// 二回呼んだ後。
    #[save(4)]
    Last,
}

/// 一回の呼び出しがすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flash {
    /// 次の状態。
    pub next: Phase,
    /// 戻り値が 0 でない。
    pub returns: bool,
    /// WM_NCACTIVATE で描く枠 (真は活性の見た目)。何も送らなければ `None`。
    pub draws: Option<bool>,
}

/// 一回の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Call {
    /// FlashWindow の invert。
    pub invert: bool,
    /// ウィンドウが活性 (前面のアプリの活性のウィンドウ)。
    pub active: bool,
}

/// 状態 `phase` のウィンドウへの呼び出し `call`。
///
/// # 契約
/// - 後: 次の状態・戻り値・送る WM_NCACTIVATE の wparam @test(tests::three_calls_return_to_the_start) @test(sake::guests flashw::the_default_host_matches_windows)
#[must_use]
pub const fn flash(phase: Phase, Call { invert, active }: Call) -> Flash {
    let (next, returns, draws) = match (phase, invert) {
        (Phase::Start, true) => (Phase::Lit, true, Some(false)),
        (Phase::Start, false) => (Phase::Doused, active, None),
        (Phase::Lit, true) => (Phase::Last, false, Some(true)),
        (Phase::Doused, true) => (Phase::Last, !active, Some(active)),
        (Phase::Lit, false) => (Phase::Last, false, None),
        (Phase::Doused, false) => (Phase::Last, !active, None),
        (Phase::Last, true | false) => (Phase::Start, false, Some(active)),
    };
    Flash { next, returns, draws }
}
