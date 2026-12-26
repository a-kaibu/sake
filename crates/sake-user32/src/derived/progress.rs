//! 進み具合の棒 (Common-Controls 6 の msctls_progress32) の手続きを受け継いだウィンドウ (体験版 c02c の「インストール中」のページの TNewProgressBar)。
//!
//! 日本語版 Windows 実機 (808、guest/wizprog.ja-golden と guest/wizrange.ja-golden):
//! - PBM_SETPOS は範囲に収めた位置を覚えて前の位置を返す。伸びの途中でもっと上にすれば、今の時刻の位置から伸び直して描き直しを求める。増えれば、見せる位置が GetTickCount の時計で 500 ms かけてまっすぐ伸び、
//!   33 ms ごとの番号 2 のタイマーが描き直しを求める。減れば直ぐに替わる。同じならその場で描き直し、最後のエラーを 0 にする。
//! - 伸び終わって 1 秒 (番号 3 のタイマー) 経つと、光が左の外から、番号 2 のタイマーごとに 12 画素ずつ流れ、塗りの右の端を過ぎれば、
//!   また 1 秒休む。いっぱいなら流れない。
//! - WM_PAINT は、消去を求められていれば自分へ WM_ERASEBKGND を送り、枠の上に塗りを、その上に光を、その上に塗りを明るくする絵を重ねる。光は塗りの右の端で切れ、明るくする絵は光が真ん中に来るまで濃くなり、また薄くなる。
//! - PBM_SETRANGE と PBM_SETRANGE32 は位置を新しい範囲に収めて描き直し、前の範囲を返す。PBM_SETSTATE は前の状態を返し、知らない状態には 0 を返す。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake::end::End;
use sake::win::Reply;
use sake::win::args::{Lparam, MessageNumber, Wparam};
use sake::win::api::{TRUE, unsupported};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_gdi32::Hgdi;
use sake_gdi32::look::Op;
use sake_gdi32::surface::Area;
use sake::win::state;
use crate::User;
use sake_gdi32::progress::{self, LIGHT_SPAN, Part};
use sake::win::kernel32::muldiv::{Ratio, mul_div};
use super::super::api::{WM_CREATE, WM_DESTROY, WM_MOVE, WM_NCCALCSIZE, WM_NCDESTROY, WM_SIZE, WM_UAHDESTROYWINDOW};
use super::super::control::{WM_GETDLGCODE, WM_GETFONT, WM_SETFONT, clamp};
use super::super::caption::GWL_EXSTYLE;
use super::super::defproc::{WM_ERASEBKGND, WM_NCPAINT, WM_SHOWWINDOW, WM_STYLECHANGED, WM_STYLECHANGING, def_window_proc_a};
use super::super::input::{WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use super::super::message::TickCount;
use super::super::retrieve::WM_PAINT;
use super::super::seq::{self, Done, Effect, Step};
use super::super::wintext::WM_GETTEXTLENGTH;
use super::super::{Hwnd, Role, WM_TIMER, needs};
use super::paint::Stage;
use super::{Creation, Derived, PROGRESS_PROC as API};

/// 測った作成の様式 (WS_CHILD | WS_CLIPSIBLINGS | PBS_SMOOTH)。
const MEASURED_STYLE: u32 = 0x4400_0001;
/// PBM_SETRANGE。
const PBM_SETRANGE: u32 = 0x0401;
/// PBM_SETPOS。
const PBM_SETPOS: u32 = 0x0402;
/// PBM_GETRANGE。
const PBM_GETRANGE: u32 = 0x0407;
/// PBM_GETPOS。
const PBM_GETPOS: u32 = 0x0408;
/// PBM_SETRANGE32。
const PBM_SETRANGE32: u32 = 0x0406;
/// PBM_GETSTATE。
const PBM_GETSTATE: u32 = 0x0411;
/// PBM_SETSTATE。
const PBM_SETSTATE: u32 = 0x0410;
/// PBST_NORMAL。
const NORMAL: u32 = 1;
/// PBST_ERROR。
const ERROR: u32 = 2;
/// PBST_PAUSED。
const PAUSED: u32 = 3;
/// 動かすタイマーの番号と周期 (ミリ秒)。
const MOVE: (u32, u32) = (2, 33);
/// 光の休みのタイマーの番号と周期 (ミリ秒)。
const REST: (u32, u32) = (3, 1000);
/// 伸びるのにかかる時間 (ミリ秒)。
const SPAN: u32 = 500;
/// 前に描いてからこの時間 (ミリ秒) を過ぎていれば、伸びている棒を動かすタイマーがその場で描く。実機の GetTickCount は約 15.6 ms ごとに進み、
/// 141 ms では求めるだけ、156 ms ではその場で描いた。
const STALE: u32 = 150;
/// 光が一度に進む幅。
const STRIDE: i32 = 12;

/// 進み具合の棒の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Bar {
    /// 範囲の下。
    #[save(1)]
    low: i32,
    /// 範囲の上。
    #[save(2)]
    high: i32,
    /// 位置。
    #[save(3)]
    pos: i32,
    /// 今見せている位置。
    #[save(4)]
    shown: i32,
    /// 伸びているなら、伸び始めの位置と GetTickCount の値。
    #[save(5)]
    growth: Option<(i32, u32)>,
    /// 流れている光の左の端 (前に描いたところ)。
    #[save(6)]
    light: Option<i32>,
    /// 動かすタイマーがあるか。
    #[save(7)]
    moving: bool,
    /// 光の休みのタイマーがあるか。
    #[save(8)]
    resting: bool,
    /// 前に描いたときの GetTickCount の値 (描いたことがなければ `None`)。
    #[save(9)]
    painted: Option<u32>,
    /// WM_SETFONT のフォント。
    #[save(10)]
    font: u32,
}

/// 状態が替わった後の描き直し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Redraw {
    /// 描き直さない。
    Keep,
    /// 全体を、消去も求めて、後で描き直させる。
    Later,
    /// 全体をその場で描き直す。
    Now,
}

impl Bar {
    /// 作ったばかりの棒。
    const NEW: Bar = Bar { low: 0, high: 100, pos: 0, shown: 0, growth: None, light: None, moving: false, resting: false, painted: None, font: 0 };

    /// 位置を `pos` にした (時計は `now`)。
    ///
    /// # 契約
    /// - 後: 範囲に収めた位置を覚える。増えれば今の時刻の位置 (伸びていなければ見せている位置) から伸び始め (伸びの途中なら描き直しを求め)、減れば見せる位置も替わる。替わるなら動かすタイマーを要り、光が流れておらずいっぱいでないなら休みのタイマーも要る。光が流れていれば後で、同じか減ればその場で描き直し、他は描き直さない @kani(user_bar_positions) @test(sake::wizard wizprog_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 位置と時刻はどの値でも (範囲に収める)
    #[must_use]
    #[flux_rs::spec(fn(Self, i32, u32) -> (Bar, Redraw))]
    fn moved(self, pos: i32, now: u32) -> (Bar, Redraw) {
        let pos = clamp(pos, self.low, self.high);
        if pos == self.pos {
            return (self, Redraw::Now);
        }
        let resting = self.resting || self.light.is_none() && pos != self.high;
        let grows = pos > self.pos;
        let redraw = match (self.light, grows, self.growth) {
            (Some(_), ..) | (None, true, Some(_)) => Redraw::Later,
            (None, true, None) => Redraw::Keep,
            (None, false, _) => Redraw::Now,
        };
        // 伸びの途中なら、前に描いた位置ではなく、今の時刻の位置から伸び直す。
        let from = match self.growth {
            Some((from, begun)) => grown(from, self.pos, now.wrapping_sub(begun)).absent(Absent::Declined, self.pos),
            None => self.shown,
        };
        let (shown, growth) = if grows { (from, Some((from, now))) } else { (pos, None) };
        (Bar { pos, shown, growth, moving: self.moving || grows, resting, ..self }, redraw)
    }

    /// 範囲を `low` から `high` にした (`visible` なら見えている)。
    ///
    /// # 契約
    /// - 拒む: 空の範囲、位置より上から始まる範囲 (Windows は位置を伸ばす)、伸びているか光っている棒、見えていて範囲が同じ棒は `None`
    /// - 後: 位置と見せている位置を新しい範囲に収め、その場で描き直す。他は変えない @kani(user_bar_new_ranges) @test(sake::wizard wizrange_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 範囲はどの値でも (空かを見て収めるだけ)
    #[must_use]
    #[flux_rs::spec(fn(Self, i32, i32, bool) -> Option<(Bar, Redraw)>)]
    const fn ranged(self, low: i32, high: i32, visible: bool) -> Option<(Bar, Redraw)> {
        if low >= high || self.pos < low || self.shown < low || self.growth.is_some() || self.light.is_some() || visible && low == self.low && high == self.high {
            return None;
        }
        Some((Bar { low, high, pos: clamp(self.pos, low, high), shown: clamp(self.shown, low, high), ..self }, Redraw::Now))
    }

    /// 動かすタイマーが届いた (時計は `now`)。
    ///
    /// # 契約
    /// - 後: 伸びている間は [`grown`] の位置を、伸び終われば位置を見せて、描いたことがあって前に描いてから [`STALE`] を過ぎていればその場で、他は後で描き直す。伸びていなければ、光が流れているときだけ後で描き直す。どちらも終わっていればタイマーは要らず、いっぱいになれば休みのタイマーも要らない @kani(user_bar_ticks) @test(sake::wizard wizprog_matches_japanese_windows) @test(sake::wizard wizbeat_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 時刻はどの値でも (引いて比べるだけ)
    #[must_use]
    #[flux_rs::spec(fn(Self, u32) -> (Bar, Redraw))]
    fn ticked(self, now: u32) -> (Bar, Redraw) {
        let lit = self.light.is_some();
        let Some((from, begun)) = self.growth else {
            return (Bar { moving: lit, ..self }, if lit { Redraw::Later } else { Redraw::Keep });
        };
        let stale = self.painted.is_some_and(|painted| now.wrapping_sub(painted) > STALE);
        let redraw = if stale { Redraw::Now } else { Redraw::Later };
        match grown(from, self.pos, now.wrapping_sub(begun)) {
            Some(shown) => (Bar { shown, ..self }, redraw),
            None => (Bar { shown: self.pos, growth: None, moving: lit, resting: self.resting && self.pos != self.high, ..self }, redraw),
        }
    }

    /// 休みのタイマーが届いた。
    ///
    /// # 契約
    /// - 後: 休みのタイマーは要らなくなる。光が流れておらずいっぱいでなければ、光が左の外から流れ始め、動かすタイマーが要る @kani(user_bar_rests) @test(sake::wizard wizprog_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[must_use]
    #[flux_rs::spec(fn(Self) -> Bar)]
    const fn rested(self) -> Bar {
        if self.light.is_some() || self.pos == self.high { Bar { resting: false, ..self } } else { Bar { light: Some(-LIGHT_SPAN), moving: true, resting: false, ..self } }
    }

    /// 塗りの右の端が `right` のところに、棒を描く。描いた後の状態と、描く光の左の端。
    ///
    /// # 契約
    /// - 後: 流れている光は一歩進む。塗りの右の端を過ぎれば流れ終わって描かず、いっぱいでなければ休みのタイマーが要る @kani(user_bar_lights) @test(sake::wizard wizprog_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 座標はどの値でも (比べるだけ)
    #[must_use]
    #[flux_rs::spec(fn(Self, i32) -> (Bar, Option<i32>))]
    const fn drawn(self, right: i32) -> (Bar, Option<i32>) {
        let Some(light) = self.light else { return (self, None) };
        let light = light.saturating_add(STRIDE);
        if light < right { (Bar { light: Some(light), ..self }, Some(light)) } else { (Bar { light: None, resting: self.resting || self.pos != self.high, ..self }, None) }
    }

    /// 幅 `width` の棒の、見せている位置までの塗りの幅。
    ///
    /// # 契約
    /// - 拒む: 範囲が空か、引けない大きさなら `None`
    /// - 後: 幅 × (見せている位置 - 下) / (上 - 下) の最も近い数 @test(sake::wizard wizprog_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 幅はどの値でも (掛けて割るだけ)
    #[must_use]
    #[flux_rs::spec(fn(Self, i32) -> Option<i32>)]
    fn filled(self, width: i32) -> Option<i32> {
        let span = self.high.checked_sub(self.low).filter(|span| *span > 0)?;
        Some(mul_div(width, Ratio { num: self.shown.checked_sub(self.low)?, den: span }))
    }
}

/// 位置 `from` から `to` へ伸び始めて `elapsed` ミリ秒後に見せる位置。
///
/// # 契約
/// - 拒む: [`SPAN`] ミリ秒経って伸び終わっていれば `None`
/// - 後: まっすぐ伸びる位置 (`from` 以上 `to` 以下) @kani(user_bar_growth) @test(sake::wizard wizprog_matches_japanese_windows)
///
/// 篩型で絞らない: 位置と時間はどの値でも (範囲に収める)
#[must_use]
#[flux_rs::spec(fn(i32, i32, u32) -> Option<i32>)]
fn grown(from: i32, to: i32, elapsed: u32) -> Option<i32> {
    if elapsed >= SPAN {
        return None;
    }
    let (start, end) = (i64::from(from), i64::from(to));
    let gone = end.saturating_sub(start).saturating_mul(i64::from(elapsed)).checked_div(i64::from(SPAN))?;
    i32::try_from(start.saturating_add(gone)).ok()
}

/// 左の端が `light` の光が、右の端が `right` の塗りの上を流れるときの、塗りを明るくする絵の濃さ (255 で割る)。
///
/// # 契約
/// - 後: 光が左の外から右の端まで動く道のりの、進んだ割合の 511 倍の最も近い数 (真ん中なら大きい方) が 255 までならその数、超えれば 511 から引いた数。道のりの外は 0 @kani(user_bar_shares) @test(sake::wizard wizrange_matches_japanese_windows) @test(sake::wizard wizprog_matches_japanese_windows)
///
/// 篩型で絞らない: 座標はどの値でも (飽和する)
#[must_use]
#[flux_rs::spec(fn(i32, i32) -> u8)]
fn share(light: i32, right: i32) -> u8 {
    let (gone, whole) = (i64::from(light.saturating_add(LIGHT_SPAN)), i64::from(right.saturating_add(LIGHT_SPAN)));
    let step = gone.saturating_mul(1022).saturating_add(whole).checked_div(whole.saturating_mul(2)).absent(Absent::DividedByZero, 0);
    let [share, ..] = step.min(511_i64.saturating_sub(step)).clamp(0, 255).to_le_bytes();
    share
}

/// 棒の、状態に依らないメッセージの答え。
///
/// # 契約
/// - 拒む: 測っていないメッセージと、PBST_ERROR か PBST_PAUSED にする PBM_SETSTATE は `None`
/// - 後: PBM_GETSTATE と、PBST_NORMAL にする PBM_SETSTATE は PBST_NORMAL、知らない状態にする PBM_SETSTATE は 0、WM_ERASEBKGND は TRUE、WM_GETDLGCODE・WM_GETTEXTLENGTH・拡張の様式の知らせ・WM_CREATE・WM_SIZE・WM_MOVE・WM_SHOWWINDOW・破棄のメッセージは 0 @kani(user_bar_answers) @test(sake::wizard wizprog_matches_japanese_windows)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(u32, u32) -> Option<u32>)]
const fn answer(message: u32, wparam: u32) -> Option<u32> {
    match (message, wparam) {
        (PBM_GETSTATE, 0) | (PBM_SETSTATE, NORMAL) => Some(NORMAL),
        (PBM_SETSTATE, state) if state != ERROR && state != PAUSED => Some(0),
        (WM_ERASEBKGND, _) => Some(TRUE),
        (WM_GETDLGCODE | WM_GETTEXTLENGTH, 0)
        | (WM_STYLECHANGING | WM_STYLECHANGED, GWL_EXSTYLE)
        | (WM_CREATE | WM_SIZE | WM_MOVE | WM_SHOWWINDOW | WM_DESTROY | WM_NCDESTROY | WM_UAHDESTROYWINDOW, _) => Some(0),
        _ => None,
    }
}

/// 範囲 `low` から `high` の、MAKELONG の語。
///
/// # 契約
/// - 拒む: 16 ビットに入らない範囲は `None`
/// - 後: 下が下の 16 ビット、上が上の 16 ビット @kani(user_bar_ranges)
///
/// 篩型で絞らない: 範囲はどの値でも (入るかを見るだけ)
#[must_use]
#[flux_rs::spec(fn(i32, i32) -> Option<u32>)]
fn packed(low: i32, high: i32) -> Option<u32> {
    let ([low0, low1], [high0, high1]) = (u16::try_from(low).ok()?.to_le_bytes(), u16::try_from(high).ok()?.to_le_bytes());
    Some(u32::from_le_bytes([low0, low1, high0, high1]))
}

/// [`packed`] の逆: 語 `range` の下と上。
///
/// # 契約
/// - 後: 下の 16 ビットと上の 16 ビット @kani(user_bar_ranges)
///
/// 篩型で絞らない: 語はどの値でも (分けるだけ)
#[must_use]
#[flux_rs::spec(fn(u32) -> (i32, i32))]
const fn unpacked(range: u32) -> (i32, i32) {
    let [low0, low1, high0, high1] = range.to_le_bytes();
    (i32::from_le_bytes([low0, low1, 0, 0]), i32::from_le_bytes([high0, high1, 0, 0]))
}

/// WM_NCCREATE を受けた棒を作る。
///
/// # 契約
/// - 拒む: 測った様式でないか、題名があれば `End`。題名を読めなければ access violation
/// - 後: 状態を持たせ、最後のエラーを 0 にして拡張の様式の WM_STYLECHANGING を、6 にして WM_STYLECHANGED を自分へ送り、TRUE を返す列を始める @test(sake::wizard wizprog_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 状態を持たせた後で列を始める途中で止まる
pub(super) fn create(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, creation: Creation) -> Result<Reply, End> {
    let text = match super::super::control::messages::control_text(ctx, API, creation.title)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    if creation.style != MEASURED_STYLE || creation.ex_style != 0 || !text.is_empty() {
        return Err(unsupported(API, User32Case::UnmeasuredDerivedCreation));
    }
    super::adopt(ctx, hwnd, Derived::Progress(Bar::NEW))?;
    let [changing, changed] = super::rich::styles(hwnd, GWL_EXSTYLE, 0);
    let steps = vec![Step::Succeed, changing, Step::Error(WinError::INVALID_HANDLE), changed];
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

/// 状態を `bar` に替え、要るようになったタイマーを置き、要らなくなったタイマーを外す。
///
/// # 契約
/// - 拒む: 棒でないウィンドウは内部の不変条件の違反、タイマーの番号が尽きれば `End`
/// - 後: 状態が `bar` で、[`MOVE`] と [`REST`] のタイマーが `bar` の要るものだけある @test(sake::wizard wizprog_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 状態を替えた後でタイマーを置けずに止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Bar) -> Result<(), End>)]
fn keep(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, bar: Bar) -> Result<(), End> {
    let now = ctx.now();
    let user = ctx.dll_mut();
    let window = user.windows.get_mut(hwnd).ok_or(state("棒のウィンドウが無い"))?;
    let thread = window.thread;
    let Role::Derived(derived) = &mut window.role else { return Err(state("棒の状態が無い")) };
    let Derived::Progress(held) = derived.as_mut() else { return Err(state("棒でないウィンドウ")) };
    let old = core::mem::replace(held, bar);
    for ((id, period), had, wants) in [(MOVE, old.moving, bar.moving), (REST, old.resting, bar.resting)] {
        if wants && !had {
            user.set_timer(thread, hwnd.0, id, period, 0, now).ok_or(End::Limit(kome::Resource::HostMemory))?;
        } else if had && !wants {
            user.kill_timer(thread, hwnd.0, id);
        }
    }
    Ok(())
}

/// 状態を `bar` に替え、`redraw` の通りに描き直して `value` を返す。
///
/// # 契約
/// - 拒む: [`keep`] の拒むもの
/// - 後: 見えていれば、後で描き直すなら全体を消去も求めて更新の領域にし、その場で描き直すなら消去を求めずに更新の領域にし、WM_PAINT も送って最後のエラーを 0 にする。見えていなければ描き直しも最後のエラーの変更も無い。`value` を返す @test(sake::wizard wizprog_matches_japanese_windows) @test(sake::wizard wizrange_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 状態を替えた後で止まる
///
/// 篩型で絞らない: 値はどれでも (返すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, (Bar, Redraw), u32) -> Result<Reply, End>)]
fn change(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, (bar, redraw): (Bar, Redraw), value: u32) -> Result<Reply, End> {
    keep(ctx, hwnd, bar)?;
    if redraw == Redraw::Keep || !super::super::family::shown(ctx.dll(), hwnd) {
        return Ok(Reply::Return(value));
    }
    let now = redraw == Redraw::Now;
    let mut steps = vec![Step::Effect(Effect::Redraw { hwnd, erase: !now })];
    if now {
        steps.extend([Step::Paint(hwnd), Step::Succeed]);
    }
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(value))
}

/// 棒 `hwnd` のメッセージ (状態は `bar`)。
///
/// # 契約
/// - 拒む: 測っていないメッセージ、16 ビットに入らない前の範囲、[`Bar::ranged`] の拒む範囲の変更なら `End`
/// - 後: [`answer`] の答え。PBM_SETRANGE と PBM_SETRANGE32 は [`Bar::ranged`] で前の範囲、PBM_GETRANGE は下か上、PBM_SETPOS は [`Bar::moved`] で前の位置、PBM_GETPOS は位置。WM_SETFONT はフォントを覚えて前のフォント、WM_GETFONT はフォント。WM_TIMER は [`Bar::ticked`] か [`Bar::rested`] で 0。WM_PAINT は [`paint`]。他の測ったメッセージは DefWindowProcA と同じ @test(sake::wizard wizprog_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 状態を替えた後で止まる
///
/// 篩型で絞らない: ゲストの手続きの引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Bar, [u32; 3]) -> Result<Reply, End>)]
pub(super) fn message(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, bar: Bar, [message, wparam, lparam]: [u32; 3]) -> Result<Reply, End> {
    if let Some(value) = answer(message, wparam) {
        return Ok(Reply::Return(value));
    }
    let refuse = || unsupported(API, User32Case::UnmeasuredDerivedMessage);
    let now = TickCount::at(ctx.now()).get();
    match message {
        PBM_SETRANGE | PBM_SETRANGE32 => {
            let old = packed(bar.low, bar.high).ok_or_else(refuse)?;
            let (low, high) = if message == PBM_SETRANGE { unpacked(lparam) } else { (wparam.cast_signed(), lparam.cast_signed()) };
            let visible = super::super::family::shown(ctx.dll(), hwnd);
            change(ctx, hwnd, bar.ranged(low, high, visible).ok_or_else(refuse)?, old)
        }
        PBM_GETRANGE if lparam == 0 => Ok(Reply::Return(if wparam == 0 { bar.high } else { bar.low }.cast_unsigned())),
        PBM_SETPOS => change(ctx, hwnd, bar.moved(wparam.cast_signed(), now), bar.pos.cast_unsigned()),
        PBM_GETPOS => Ok(Reply::Return(bar.pos.cast_unsigned())),
        WM_GETFONT => Ok(Reply::Return(bar.font)),
        WM_SETFONT => {
            keep(ctx, hwnd, Bar { font: wparam, ..bar })?;
            Ok(Reply::Return(bar.font))
        }
        WM_TIMER if wparam == MOVE.0 => change(ctx, hwnd, bar.ticked(now), 0),
        WM_TIMER if wparam == REST.0 => change(ctx, hwnd, (bar.rested(), Redraw::Keep), 0),
        WM_PAINT => paint(ctx, hwnd),
        WM_NCCALCSIZE | WM_NCPAINT | WM_WINDOWPOSCHANGING | WM_WINDOWPOSCHANGED => def_window_proc_a(ctx, (hwnd, MessageNumber(message), Wparam(wparam), Lparam(lparam))),
        _ => Err(refuse()),
    }
}

/// 棒 `hwnd` の WM_PAINT。
///
/// # 契約
/// - 拒む: [`super::paint::begin`] の拒むものなら `End`
/// - 後: 消去を求められていれば自分へ WM_ERASEBKGND を送り、[`draw`] で描いて更新の領域を空にし、最後のエラーを 0 にして 0 を返す列を始める @test(sake::wizard wizprog_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC を作った後で止まる
fn paint(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Reply, End> {
    let (whole, mut steps) = super::paint::begin(ctx, hwnd)?;
    let dc = needs::window_dc(ctx, hwnd, Some(whole))?;
    steps.extend([Step::Derived { hwnd, dc, stage: Stage::Bar }, Step::Effect(Effect::Validate(hwnd)), Step::Succeed]);
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(0))
}

/// 棒 `hwnd` を DC `dc` に描き、流れる光を一歩進める。
///
/// # 契約
/// - 拒む: 測っていない高さ、空の範囲、[`keep`] と [`needs::draw_look`] の拒むもの
/// - 後: 枠、見せている位置までの塗り、塗りの右の端で切った光と、[`share`] に薄めた塗りを明るくする絵を重ね、状態が、描いた時刻を覚えた [`Bar::drawn`] の後のもの @test(sake::wizard wizprog_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く途中で止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Bar, Hgdi) -> Result<(), End>)]
pub(super) fn draw(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, bar: Bar, dc: Hgdi) -> Result<(), End> {
    let refuse = || unsupported(API, User32Case::UnmeasuredControlFace);
    let whole = seq::window_bounds(ctx, hwnd)?;
    let width = i32::try_from(whole.right).map_err(|_| refuse())?;
    let right = bar.filled(width).ok_or_else(refuse)?;
    let (bar, light) = bar.drawn(right);
    let mut ops = progress::ops(Part::Frame, whole).ok_or_else(refuse)?;
    let filled = Area { right: i64::from(right), ..whole };
    if right > 0 {
        ops.extend(progress::ops(Part::Fill, filled).ok_or_else(refuse)?);
    }
    if let Some(light) = light.filter(|_| right > 0) {
        let (left, share) = (i64::from(light), share(light, right));
        ops.push(Op::Within(filled));
        ops.extend(progress::ops(Part::Light, Area { left, right: left.saturating_add(i64::from(LIGHT_SPAN)), ..whole }).ok_or_else(refuse)?);
        ops.extend(progress::ops(Part::Pulse { share }, filled).ok_or_else(refuse)?);
    }
    let painted = Some(TickCount::at(ctx.now()).get());
    keep(ctx, hwnd, Bar { painted, ..bar })?;
    needs::draw_look(ctx, dc, &ops)
}

#[cfg(kani)]
mod proofs;
