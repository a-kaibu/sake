//! FlashWindow と FlashWindowEx の、ウィンドウごとの状態と呼び出しの結果。
//!
//! FlashWindow は Windows 実機 (guest/flashw.golden) で、活性と非活性のウィンドウへの呼び出しの並びから測った。状態は呼び出しの
//! たびに進み、どの並びでも三回で始めに戻る。活性のウィンドウと非活性のウィンドウは、戻り値と描く枠が違う所がある。
//!
//! FlashWindowEx (guest/flashex.golden・flashex2.golden・flashmore.golden・flashoff.golden) は同じ状態を使う。`Lit` は反転して消した枠、`Last` は
//! 点けた枠で、呼び出しは枠を一回反転して前の枠が点いていたかを返し、回数かタイマーの指定があれば点滅を始める。点滅の一打ちは
//! 枠を反転し、点けた枠を消すときに回数を一つ使う。使い切れば活性に合わせた枠を描いて始めに戻る。活性の替わりは状態を変えない。

pub mod calls;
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

/// FLASHW_CAPTION。
const CAPTION: u32 = 1;
/// FLASHW_TRAY。
const TRAY: u32 = 2;
/// FLASHW_TIMER。
const TIMER: u32 = 4;
/// FLASHW_TIMERNOFG の FLASHW_TIMER の外の印。
const NO_FOREGROUND: u32 = 8;

/// FlashWindowEx の旗が点けるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Wants {
    /// 題名の欄と枠を点滅させる (FLASHW_CAPTION)。
    #[save(1)]
    pub caption: bool,
    /// タスクバーのボタンを点滅させる (FLASHW_TRAY)。
    #[save(2)]
    pub tray: bool,
    /// 回数が 0 なら止めるまで点滅する (FLASHW_TIMER)。
    #[save(3)]
    pub endless: bool,
    /// 前面に来たら終える (FLASHW_TIMERNOFG)。
    #[save(4)]
    pub until_foreground: bool,
}

/// FlashWindowEx の旗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// FLASHW_STOP。
    Stop,
    /// 点滅させる。
    Flash(Wants),
}

/// FlashWindowEx の dwFlags の意味。
///
/// # 契約
/// - 拒む: 下の四ビットの外の印は `None`
/// - 後: 0 は止める指定 @test(tests::flags_are_read_bit_by_bit)
#[must_use]
pub const fn asked(flags: u32) -> Option<Asked> {
    if flags & !(CAPTION | TRAY | TIMER | NO_FOREGROUND) != 0 {
        return None;
    }
    if flags == 0 {
        return Some(Asked::Stop);
    }
    Some(Asked::Flash(Wants { caption: flags & CAPTION != 0, tray: flags & TRAY != 0, endless: flags & TIMER != 0, until_foreground: flags & NO_FOREGROUND != 0 }))
}

/// 始まっている点滅。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Run {
    /// 残りの回数 (止めるまで点滅するなら `None`)。
    #[save(1)]
    pub left: Option<u32>,
    /// 点けるもの。
    #[save(2)]
    pub wants: Wants,
}

/// ウィンドウの点滅。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct State {
    /// 呼び出しの並びの中の位置。
    #[save(1)]
    pub phase: Phase,
    /// 始まっている点滅。
    #[save(2)]
    pub run: Option<Run>,
    /// FlashWindowEx の戻り値になる、点けた印。始めでは使わない。
    #[save(3, absent = false)]
    pub flag: bool,
}

/// 一つの出来事がウィンドウにすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    /// 次の状態。始めで点滅が無ければ忘れてよい。
    pub next: State,
    /// 戻り値が 0 でない。
    pub returns: bool,
    /// WM_NCACTIVATE で描く枠。何も送らなければ `None`。
    pub draws: Option<bool>,
}

/// FlashWindowEx の見る点けた印。始めは `start` の答え。
const fn flagged(state: State, start: bool) -> bool {
    match state.phase {
        Phase::Start => start,
        Phase::Lit | Phase::Doused | Phase::Last => state.flag,
    }
}

/// 点いていた枠 `was` を反転した位置。
const fn flipped(was: bool) -> Phase {
    if was { Phase::Lit } else { Phase::Last }
}

/// FlashWindowEx で点滅を頼む。
///
/// # 契約
/// - 後: 枠を一回反転し、前の点けた印を返す ([`Phase::Doused`] からは FlashWindow(TRUE) と同じ)。回数が 0 でないか止めるまでの指定なら点滅を始め、他は始まっている点滅を残り一回にする @test(tests::an_asked_flash_toggles_and_runs) @test(tests::the_recorded_mixes_match)
#[must_use]
pub const fn start(state: State, wants: Wants, count: u32, active: bool) -> Step {
    let (was, next, draws, flag) = if matches!(state.phase, Phase::Doused) {
        let done = flash(state.phase, Call { invert: true, active });
        (done.returns, done.next, done.draws, !active)
    } else {
        let was = flagged(state, wants.caption || active);
        (was, flipped(was), Some(!was), !was)
    };
    let run = if count != 0 {
        Some(Run { left: Some(count), wants })
    } else if wants.endless {
        Some(Run { left: None, wants })
    } else if state.run.is_some() {
        Some(Run { left: Some(1), wants })
    } else {
        None
    };
    let draws = if wants.caption { draws } else { None };
    Step { next: State { phase: next, run, flag }, returns: was, draws }
}

/// FlashWindow。点滅の途中なら残り一回になる。
///
/// # 契約
/// - 後: [`flash`] の通りに状態を進め、描けば点けた印を替える。始めに戻れば点滅を終える @test(tests::a_plain_flash_leaves_one_cycle) @test(tests::the_recorded_mixes_match)
#[must_use]
pub const fn plain(state: State, call: Call) -> Step {
    let done = flash(state.phase, call);
    let flag = matches!(done.draws, Some(true)) || done.draws.is_none() && state.flag;
    let run = match (state.run, done.next) {
        (Some(run), Phase::Lit | Phase::Doused | Phase::Last) => Some(Run { left: Some(1), wants: run.wants }),
        (_, Phase::Start) | (None, _) => None,
    };
    Step { next: State { phase: done.next, run, flag }, returns: done.returns, draws: done.draws }
}

/// 一打ちのときに見たウィンドウとアプリの様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seen {
    /// ウィンドウが活性。
    pub active: bool,
    /// アプリが前面にいる。
    pub foreground: bool,
}

/// 始まっている点滅の一打ち。点滅が無ければ何もしない。
///
/// # 契約
/// - 後: 前面を待つ指定で前面にいるか、点けるものが無いか、回数を使い切れば、活性に合わせた枠を描いて始めに戻る。他は枠を反転する @test(tests::a_counted_flash_ends_on_the_activation) @test(tests::an_endless_flash_never_ends_by_itself)
#[must_use]
pub const fn tick(state: State, Seen { active, foreground }: Seen) -> Step {
    let Some(Run { left, wants }) = state.run else { return Step { next: state, returns: false, draws: None } };
    let done = Step { next: State { phase: Phase::Start, run: None, flag: false }, returns: false, draws: Some(active) };
    if wants.until_foreground && foreground || !wants.caption && !wants.tray {
        return done;
    }
    let was = matches!(state.phase, Phase::Last) || matches!(state.phase, Phase::Start | Phase::Doused) && active;
    let left = match (was, left) {
        (true, Some(0 | 1)) => return done,
        (true, Some(left)) => Some(left.saturating_sub(1)),
        (_, left) => left,
    };
    let draws = if wants.caption { Some(!was) } else { None };
    Step { next: State { phase: flipped(was), run: Some(Run { left, wants }), flag: !was }, returns: false, draws }
}

/// FLASHW_STOP。
///
/// # 契約
/// - 後: 点けた印 (始めは活性か) を返し、活性に合わせた枠を描いて始めに戻る @test(tests::stopping_returns_to_the_activation)
#[must_use]
pub const fn stop(state: State, active: bool) -> Step {
    Step { next: State { phase: Phase::Start, run: None, flag: false }, returns: flagged(state, active), draws: Some(active) }
}

/// FLASHWINFO の cbSize の外の欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Info {
    /// 点滅させるウィンドウ。
    pub window: u32,
    /// dwFlags。
    pub flags: u32,
    /// uCount。
    pub count: u32,
    /// dwTimeout (ミリ秒)。
    pub timeout: u32,
}

/// 番地の幅が 32 ビットの FLASHWINFO の大きさ。
pub const NARROW_INFO: usize = 20;
/// 番地の幅が 64 ビットの FLASHWINFO の大きさ。
pub const WIDE_INFO: usize = 32;

/// FLASHWINFO のバイト列 (長さが幅を表す) の欄。
///
/// # 契約
/// - 拒む: 長さがどちらの大きさでもないか、cbSize が長さと違えば `None`
/// - 後: HWND の下の 32 ビットと他の欄 @test(tests::a_flash_info_is_read_by_its_width)
#[must_use]
pub fn info(bytes: &[u8]) -> Option<Info> {
    let word = |start: usize| bytes.get(start..).and_then(|rest| rest.first_chunk::<4>()).map(|chunk| u32::from_le_bytes(*chunk));
    let [window, flags, count, timeout] = match bytes.len() {
        NARROW_INFO => [word(4)?, word(8)?, word(12)?, word(16)?],
        WIDE_INFO => [word(8)?, word(16)?, word(20)?, word(24)?],
        _ => return None,
    };
    (u32::try_from(bytes.len()).ok() == word(0)).then_some(Info { window, flags, count, timeout })
}

/// 点滅の一打ちの時刻 (ナノ秒) の、`now` から `interval` ミリ秒後。
///
/// # 契約
/// - 後: 間隔だけ後の時刻。あふれは飽和 @test(tests::the_next_tick_is_one_interval_later)
#[must_use]
pub fn due_after(now: u64, interval: u32) -> u64 {
    now.saturating_add(u64::from(interval).saturating_mul(1_000_000))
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
