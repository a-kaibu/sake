//! 最上位のウィンドウを ShowWindow の SW_HIDE・SW_SHOWNOACTIVATE・SW_SHOW・SW_SHOWNA で見せるか隠す列。決まりは
//! [`sake_user32_core::showing`] (Windows 実機 guest/showhide.golden・showactive.golden)。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake_user32_core::restack::Unmeasured;
use sake_user32_core::showing::{self, Behind, Command, Desk, Plan, Told};

use super::api::{OTHER_APP_WINDOW, WM_ERASEBKGND, WM_NCPAINT, WM_SHOWWINDOW};
use super::{WM_ACTIVATE, WM_NCACTIVATE, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING, size_and_move};
use crate::cases::User32Case;
use crate::group::yield_steps;
use crate::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use crate::{Hwnd, User};

/// HWND_BOTTOM。
const HWND_BOTTOM: u32 = 1;
/// SW_HIDE。
const SW_HIDE: u32 = 0;
/// SW_SHOWNOACTIVATE。
const SW_SHOWNOACTIVATE: u32 = 4;
/// SW_SHOW。
const SW_SHOW: u32 = 5;
/// SW_SHOWNA。
const SW_SHOWNA: u32 = 8;
/// WS_MINIMIZE と WS_MAXIMIZE。
const WS_PLACED: u32 = 0x2100_0000;
/// ShowWindow が前から見えていたウィンドウに返す値。
const WAS_VISIBLE: u32 = 0x18;

/// この形で扱える呼び出しなら、指定。
///
/// # 契約
/// - 後: 指定が SW_HIDE・SW_SHOWNOACTIVATE・SW_SHOWNA で、`hwnd` がメニューと子の無い最小化も最大化もしていない最上位の
///   ウィンドウで、活性でなく、アプリが前面で、見える最前面のウィンドウが無ければ指定 @test(sake::guests showhide::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
// Flux はウィンドウの表の繰り返しの閉包で内部の誤りになるので、本体は信じる。形は guest/showhide.golden の試験で守る。
#[flux_rs::trusted]
fn applies(user: &User, hwnd: Hwnd, command: u32) -> Option<Command> {
    let command = match command {
        SW_HIDE => Command::Hide,
        SW_SHOWNOACTIVATE => Command::NoActivate,
        SW_SHOW => Command::Activate,
        SW_SHOWNA => Command::Raise,
        _ => return None,
    };
    let activation = &user.desktop.activation;
    let window = user.window(hwnd.0)?;
    let plain = crate::family::listed(window.family) && window.menu.is_none() && window.children.is_empty() && window.style & WS_PLACED == 0;
    let active = activation.active();
    // 見せて活性にする形は、同じスレッドの別のウィンドウが活性のときだけ (他の形は [`super::api::show_window`] の列)。
    let other_own = active.is_some_and(|active| active != hwnd && user.window(active.0).is_some_and(|other| other.thread == window.thread));
    let measured = match command {
        Command::Activate => other_own && !window.visible(),
        Command::NoActivate => active != Some(hwnd),
        Command::Hide | Command::Raise => true,
    };
    let foreground = activation.focused() && !activation.behind() && measured;
    let topmost = user.windows.values().any(|other| other.visible() && other.ex_style & crate::frame::WS_EX_TOPMOST != 0);
    (plain && foreground && !topmost).then_some(command)
}

/// 後ろの窓の語。
pub(crate) const fn word(behind: Behind<Hwnd>) -> u32 {
    match behind {
        Behind::Unset => 0,
        Behind::Foreign => OTHER_APP_WINDOW,
        Behind::Bottom => HWND_BOTTOM,
        Behind::Window(window) => window.0,
    }
}

/// 前面で `from` から `to` へ活性を移して、フォーカスを当てる段。
///
/// # 契約
/// - 後: 活性にする・WM_NCACTIVATE (1)・WM_ACTIVATE (1)・フォーカス @test(sake::guests showactive::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (段を並べるだけ)
#[flux_rs::spec(fn(Hwnd, Hwnd) -> [Step; 4])]
pub(crate) const fn taken(from: Hwnd, to: Hwnd) -> [Step; 4] {
    [
        Step::Effect(Effect::Activate(to)),
        Step::Send(Send::values(to, WM_NCACTIVATE, 1, from.0)),
        Step::Send(Send::values(to, WM_ACTIVATE, 1, from.0)),
        Step::FocusBeforePaint(to),
    ]
}

/// [`applies`] の呼び出しなら、見せるか隠す列を始めた答え。他は `None`。
///
/// # 契約
/// - 拒む: [`Unmeasured`] の組み合わせと、順の変わる見えるウィンドウがどの見えるウィンドウとも重ならない形なら `End`
/// - 後: [`showing::plan`] の通りに WM_SHOWWINDOW・WM_WINDOWPOSCHANGING・見せるか隠すか先頭へ動かす・WM_NCPAINT と
///   WM_ERASEBKGND・WM_WINDOWPOSCHANGED を送り (初めて見せるなら WM_SIZE と WM_MOVE も)、前に見えていたかを返す。知らせの要らない
///   呼び出しは何も送らない。最後のエラーは変えない @test(sake::guests showhide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
// Flux は知らせるウィンドウの繰り返しの閉包で内部の誤りになるので、本体は信じる。
#[flux_rs::trusted]
pub(crate) fn show(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd, command: u32) -> Result<Option<Reply>, End> {
    let Some(asked) = applies(ctx.dll(), hwnd, command) else { return Ok(None) };
    let user = ctx.dll();
    let order = user.desktop.stack.front_first();
    let visible: Vec<Hwnd> = order.iter().copied().filter(|window| user.window(window.0).is_some_and(crate::Window::visible)).collect();
    let shown = visible.contains(&hwnd);
    let owner = |window: Hwnd| user.windows.get(&window).and_then(|window| crate::family::owner(window.family));
    let plan: Plan<Hwnd> = showing::plan(Desk { order, visible: &visible, active: user.desktop.activation.active(), ime_host: user.desktop.ime_host }, hwnd, asked, owner).map_err(|_unmeasured: Unmeasured| unsupported(api, User32Case::OtherZOrder))?;
    let answer = if shown { WAS_VISIBLE } else { 0 };
    if plan.changing.is_empty() {
        return Ok(Some(Reply::Return(answer)));
    }
    let window = user.window(hwnd.0).ok_or(state("見せるウィンドウが無い"))?;
    let rect = window.window;
    let client = window.client();
    let pending = window.size_pending && !shown && asked != Command::Hide;
    let overlapping = |one: Hwnd, other: Hwnd| {
        let (Some(one), Some(other)) = (user.window(one.0), user.window(other.0)) else { return false };
        !one.window.intersect(other.window).is_empty()
    };
    // 順の変わる見えるウィンドウは、他の見えるウィンドウに隠れていた所を描き直す。重ならないものは測っていない。
    if shown && plan.paint.iter().any(|one| !visible.iter().any(|other| other != one && overlapping(*one, *other))) {
        return Err(unsupported(api, User32Case::OtherZOrder));
    }
    let send = |window, message, wparam, lparam, check| Step::Send(Send { hwnd: window, message, wparam, lparam, check });
    let told = |message, told: &Told<Hwnd>, place: fn(WindowPos) -> Param| {
        send(told.window, message, Param::Value(0), place(WindowPos { hwnd: told.window, after: word(told.behind), rect: [0; 4], flags: told.flags }), Check::Nothing)
    };
    // 活性のウィンドウに関わる呼び出しは、最後のエラーを 0 にする。
    let mut steps = if plan.handoff.is_some() || user.desktop.activation.active() == Some(hwnd) { vec![Step::Succeed] } else { Vec::new() };
    steps.push(send(hwnd, WM_SHOWWINDOW, Param::Value(u32::from(asked != Command::Hide)), Param::Value(0), Check::Nothing));
    steps.extend(plan.changing.iter().map(|one| told(WM_WINDOWPOSCHANGING, one, Param::Pos)));
    match asked {
        Command::Hide => {
            if plan.raise {
                steps.push(Step::Effect(Effect::Raise(hwnd)));
            }
            steps.push(Step::Effect(Effect::Hide(hwnd)));
            // 下にあった見えるウィンドウの、隠れていた所を描き直す。
            let below = order.iter().copied().skip_while(|other| *other != hwnd).skip(1);
            steps.extend(below.filter(|other| visible.contains(other) && overlapping(hwnd, *other)).map(|other| Step::Effect(Effect::Uncover { hwnd: other, rect })));
        }
        Command::NoActivate | Command::Activate | Command::Raise => {
            if !shown {
                steps.push(Step::Effect(Effect::ShowInPlace(hwnd)));
            }
            if plan.raise {
                steps.push(Step::Effect(Effect::Raise(hwnd)));
            }
        }
    }
    let changed = |one: &Told<Hwnd>| send(one.window, WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd: one.window, after: word(one.behind), flags: one.flags }, Check::Nothing);
    let painting = |one: Hwnd| [send(one, WM_NCPAINT, Param::Value(1), Param::Value(0), Check::Nothing), send(one, WM_ERASEBKGND, Param::Dc, Param::Value(0), Check::Erase(one))];
    let uncovered = |one: Hwnd| user.window(one.0).map(|window| Step::Effect(Effect::Uncover { hwnd: one, rect: window.window })).ok_or(state("描き直すウィンドウが無い"));
    match plan.handoff {
        // 隠したあとで、次のウィンドウを描いてから活性にする。
        Some(handoff) if asked == Command::Hide => {
            steps.extend(plan.changed.iter().map(changed));
            steps.extend(yield_steps(handoff.from, handoff.to));
            steps.extend(handoff.changing.iter().map(|one| told(WM_WINDOWPOSCHANGING, one, Param::Pos)));
            if handoff.raise {
                steps.push(Step::Effect(Effect::Raise(handoff.to)));
            }
            for one in handoff.paint {
                steps.push(uncovered(one)?);
                steps.extend(painting(one));
            }
            steps.extend(handoff.changed.iter().map(changed));
            steps.extend(taken(handoff.from, handoff.to));
        }
        handoff => {
            if let Some(handoff) = handoff {
                steps.extend(yield_steps(handoff.from, handoff.to));
                steps.extend(handoff.changing.iter().map(|one| told(WM_WINDOWPOSCHANGING, one, Param::Pos)));
                steps.extend(taken(handoff.from, handoff.to));
            }
            for one in &plan.paint {
                if shown {
                    steps.push(uncovered(*one)?);
                }
                steps.extend(painting(*one));
            }
            steps.extend(plan.changed.iter().map(changed));
        }
    }
    if pending {
        steps.extend(size_and_move(hwnd, client));
        if let Some(window) = ctx.dll_mut().windows.get_mut(hwnd) {
            window.size_pending = false;
        }
    }
    steps.push(Step::Effect(Effect::Arranged));
    let thread = ctx.at().thread;
    seq::run(ctx, thread, steps, Done::Value(answer)).map(Some)
}
