//! 進み具合の棒 (Common-Controls 6 の msctls_progress32) の手続きを受け継いだウィンドウ (体験版 c02c の「インストール中」のページの TNewProgressBar)。
//!
//! 日本語版 Windows 実機 (808、guest/wizprog.ja-golden と guest/wizrange.ja-golden):
//! - PBM_SETPOS は範囲に収めた位置を覚えて前の位置を返す。伸びの途中でもっと上にすれば、今の時刻の位置から伸び直して描き直しを求める。増えれば、見せる位置が GetTickCount の時計で 500 ms かけてまっすぐ伸び、
//!   33 ms ごとの番号 2 のタイマーが描き直しを求める。減れば直ぐに替わる。同じならその場で描き直し、最後のエラーを 0 にする。
//! - 伸び終わって 1 秒 (番号 3 のタイマー) 経つと、光が左の外から、番号 2 のタイマーごとに 12 画素ずつ流れ、塗りの右の端を過ぎれば、
//!   また 1 秒休む。いっぱいなら流れない。
//! - WM_PAINT は、消去を求められていれば自分へ WM_ERASEBKGND を送り、枠の上に塗りを、その上に光を、その上に塗りを明るくする絵を重ねる。光は塗りの右の端で切れ、明るくする絵は光が真ん中に来るまで濃くなり、また薄くなる。
//! - PBM_SETRANGE と PBM_SETRANGE32 は位置を新しい範囲に収めて描き直し、前の範囲を返す。PBM_SETSTATE は前の状態を返し、知らない状態には 0 を返す。

use sake::end::End;
use sake::win::Reply;
use sake::win::args::{Lparam, MessageNumber, Wparam};
use crate::control::{Control, Kind};
use sake::win::api::{TRUE, unsupported};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_gdi32::Hgdi;
use sake_gdi32::look::Op;
use sake_gdi32::surface::Area;
use sake::win::state;
use sake_user32_core::progress::{Flow, Limits, MOVE, Portion, REST, Redraw, light_ends, packed, share, unpacked};
pub use sake_user32_core::progress::Bar;
use crate::User;
use crate::Setting;
use crate::Key;
use sake_gdi32::progress::{self, Part};
use sake_num::{Ratio, mul_div};
use super::super::api::{WM_CREATE, WM_DESTROY, WM_MOVE, WM_NCCALCSIZE, WM_NCDESTROY, WM_SIZE, WM_UAHDESTROYWINDOW};
use super::super::control::{WM_GETDLGCODE, WM_GETFONT, WM_SETFONT};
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


/// 棒の、状態に依らないメッセージの答え。
///
/// # 契約
/// - 拒む: 測っていないメッセージと、PBST_ERROR か PBST_PAUSED にする PBM_SETSTATE は `None`
/// - 後: PBM_GETSTATE と、PBST_NORMAL にする PBM_SETSTATE は PBST_NORMAL、知らない状態にする PBM_SETSTATE は 0、WM_ERASEBKGND は TRUE、WM_GETDLGCODE・WM_GETTEXTLENGTH・拡張の様式の知らせ・WM_CREATE・WM_SIZE・WM_MOVE・WM_SHOWWINDOW・破棄のメッセージは 0 @kani(user_bar_answers) @test(sake::guests japan::wizprog::the_japanese_host_matches_windows)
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

/// WM_NCCREATE を受けた棒を作る。
///
/// # 契約
/// - 拒む: 測った様式でないか、題名があれば `End`。題名を読めなければ access violation
/// - 後: 状態を持たせ、最後のエラーを 0 にして拡張の様式の WM_STYLECHANGING を、6 にして WM_STYLECHANGED を自分へ送り、TRUE を返す列を始める @test(sake::guests japan::wizprog::the_japanese_host_matches_windows)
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
/// - 後: 状態が `bar` で、[`MOVE`] と [`REST`] のタイマーが `bar` の要るものだけある @test(sake::guests japan::wizprog::the_japanese_host_matches_windows)
/// - 失敗: 変えうる ctx — 状態を替えた後でタイマーを置けずに止まる
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Bar) -> Result<(), End>)]
fn keep(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, bar: Bar) -> Result<(), End> {
    let now = ctx.now();
    let user = ctx.dll_mut();
    let thread = user.windows.get(&hwnd).ok_or(state("棒のウィンドウが無い"))?.thread;
    let other = || state("棒でないウィンドウ");
    let held = match user.roles.of_mut(hwnd) {
        Some(Role::Derived(derived)) => match derived.as_mut() {
            Derived::Progress(held) => held,
            Derived::RichEdit(_) | Derived::ListBox(_) | Derived::Button { .. } | Derived::Static { .. } | Derived::Edit(_) | Derived::ComboBox(_) | Derived::DropList => return Err(other()),
        },
        Some(Role::Control(Control { kind, .. })) => match kind {
            Kind::ThemedProgress { bar } => &mut **bar,
            Kind::TextStatic | Kind::ImageStatic { .. } | Kind::IconStatic { .. } | Kind::EtchedStatic { .. } | Kind::FrameStatic | Kind::PushButton { .. } | Kind::OwnerButton | Kind::CheckBox { .. } | Kind::GroupBox | Kind::Edit { .. } | Kind::ComboBox { .. } | Kind::Progress { .. } | Kind::RichEdit { .. } | Kind::ScrollBar { .. } | Kind::ListBox { .. } | Kind::MessageText => return Err(other()),
        },
        Some(Role::Guest | Role::Dialog(_) | Role::Screen) | None => return Err(other()),
    };
    let old = core::mem::replace(held, bar);
    for ((id, period), had, wants) in [(MOVE, old.moving, bar.moving), (REST, old.resting, bar.resting)] {
        if wants && !had {
            user.timers.set(Key { thread, hwnd: hwnd.0, id: u64::from(id) }, Setting { millis: period, proc_addr: 0 }, now).ok_or(End::Limit(kome::Resource::HostMemory))?;
        } else if had && !wants {
            user.timers.kill(Key { thread, hwnd: hwnd.0, id: u64::from(id) });
        }
    }
    Ok(())
}

/// 状態を `bar` に替え、`redraw` の通りに描き直して `value` を返す。
///
/// # 契約
/// - 拒む: [`keep`] の拒むもの
/// - 後: 見えていれば、後で描き直すなら全体を消去も求めて更新の領域にし、その場で描き直すなら消去を求めずに更新の領域にし、WM_PAINT も送って最後のエラーを 0 にする。見えていなければ描き直しも最後のエラーの変更も無い。`value` を返す @test(sake::guests japan::wizprog::the_japanese_host_matches_windows) @test(sake::guests japan::wizrange::the_japanese_host_matches_windows)
/// - 失敗: 変えうる ctx — 状態を替えた後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, (Bar, Redraw), u32) -> Result<Reply, End>)]
fn change(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, (bar, redraw): (Bar, Redraw), value: u32) -> Result<Reply, End> {
    keep(ctx, hwnd, bar)?;
    if redraw == Redraw::Keep || !ctx.dll().windows.shown(hwnd) {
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

/// ダイアログの版 6 の棒が、コントロールの手続きでなく棒の手続きで答えるメッセージ。
///
/// # 契約
/// - 後: 位置と範囲と状態の問いと指定、タイマーなら真 @test(sake::guests progcc6::the_default_host_matches_windows)
#[must_use]
#[flux_rs::spec(fn(u32) -> bool)]
pub(crate) const fn handles(message: u32) -> bool {
    matches!(message, PBM_SETRANGE | PBM_SETPOS | PBM_SETRANGE32 | PBM_GETRANGE | PBM_GETPOS | PBM_SETSTATE | PBM_GETSTATE | WM_TIMER)
}

/// 棒 `hwnd` のメッセージ (状態は `bar`)。
///
/// # 契約
/// - 拒む: 測っていないメッセージ、16 ビットに入らない前の範囲、[`Bar::ranged`] の拒む範囲の変更なら `End`
/// - 後: [`answer`] の答え。PBM_SETRANGE と PBM_SETRANGE32 は [`Bar::ranged`] で前の範囲、PBM_GETRANGE は下か上、PBM_SETPOS は [`Bar::moved`] で前の位置、PBM_GETPOS は位置。WM_SETFONT はフォントを覚えて前のフォント、WM_GETFONT はフォント。WM_TIMER は [`Bar::ticked`] か [`Bar::rested`] で 0。WM_PAINT は [`paint`]。他の測ったメッセージは DefWindowProcA と同じ @test(sake::guests japan::wizprog::the_japanese_host_matches_windows)
/// - 失敗: 変えうる ctx — 状態を替えた後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Bar, [u32; 3]) -> Result<Reply, End>)]
pub(crate) fn message(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, bar: Bar, [message, wparam, lparam]: [u32; 3]) -> Result<Reply, End> {
    if let Some(value) = answer(message, wparam) {
        return Ok(Reply::Return(value));
    }
    let refuse = || unsupported(API, User32Case::UnmeasuredDerivedMessage);
    let now = TickCount::at(ctx.now()).get();
    match message {
        PBM_SETRANGE | PBM_SETRANGE32 => {
            let old = packed(bar.limits()).ok_or_else(refuse)?;
            let limits = if message == PBM_SETRANGE { unpacked(lparam) } else { Limits { low: wparam.cast_signed(), high: lparam.cast_signed() } };
            let visible = ctx.dll().windows.shown(hwnd);
            change(ctx, hwnd, bar.ranged(limits, visible).ok_or_else(refuse)?, old)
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
/// - 後: 消去を求められていれば自分へ WM_ERASEBKGND を送り、[`draw`] で描いて更新の領域を空にし、最後のエラーを 0 にして 0 を返す列を始める @test(sake::guests japan::wizprog::the_japanese_host_matches_windows)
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
/// - 後: 枠、見せている位置までの塗り、塗りの右の端で切った光と、[`share`] に薄めた塗りを明るくする絵を重ね、状態が、描いた時刻を覚えた [`Bar::drawn`] の後のもの @test(sake::guests japan::wizprog::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Bar, Hgdi) -> Result<(), End>)]
pub(crate) fn draw(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, bar: Bar, dc: Hgdi) -> Result<(), End> {
    let refuse = || unsupported(API, User32Case::UnmeasuredControlFace);
    let whole = seq::window_bounds(ctx, hwnd)?;
    let width = i32::try_from(whole.right).map_err(|_| refuse())?;
    let Portion { gone, span } = bar.portion().ok_or_else(refuse)?;
    let right = mul_div(width, Ratio { num: gone, den: span });
    let (bar, light) = bar.drawn(right);
    let mut ops = progress::ops(Part::Frame, whole).ok_or_else(refuse)?;
    let filled = Area { right: i64::from(right), ..whole };
    if right > 0 {
        ops.extend(progress::ops(Part::Fill, filled).ok_or_else(refuse)?);
    }
    if let Some(light) = light.filter(|_| right > 0) {
        let ((left, end), share) = (light_ends(light), share(Flow { light, right }));
        ops.push(Op::Within(filled));
        ops.extend(progress::ops(Part::Light, Area { left, right: end, ..whole }).ok_or_else(refuse)?);
        ops.extend(progress::ops(Part::Pulse { share }, filled).ok_or_else(refuse)?);
    }
    let painted = Some(TickCount::at(ctx.now()).get());
    keep(ctx, hwnd, Bar { painted, ..bar })?;
    needs::draw_look(ctx, dc, &ops)
}

#[cfg(kani)]
mod proofs;
