//! 最上位のウィンドウへの SetParent(NULL)。決まりは [`sake_user32_core::unparent`] (guest/unparent.golden)。

use sake::end::End;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::{Reply, state};
use sake_user32_core::unparent::{self, Before, Flags, MOVE_FLAGS};

use crate::cases::User32Case;
use crate::group::{take_steps, yield_steps};
use crate::input::api::{OTHER_APP_WINDOW, WM_SHOWWINDOW};
use crate::input::{SWP_ZORDER, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use crate::seq::{self, Check, Done, Effect, Param, Send, Step, Words, WindowPos};
use crate::{Family, Hwnd, User};

/// WS_MINIMIZE と WS_MAXIMIZE。
const WS_PLACED: u32 = 0x2100_0000;

/// 測った形の、`hwnd` の今の状態と、活性を渡すウィンドウ。
///
/// # 契約
/// - 拒む: ゲストのクラスでないか最上位でないか、メニューか子があるか最小化か最大化、前面のアプリでないか常に手前の
///   ウィンドウがある、活性でないのに同じスレッドの活性のウィンドウが無ければ `None` @test(sake::guests unparent::the_default_host_matches_windows)
fn measured(user: &User, hwnd: Hwnd) -> Option<(Before, Option<Hwnd>)> {
    let window = user.window(hwnd.0)?;
    let plain = user.roles.of(hwnd).guest_class() && matches!(window.family, Family::Top) && !user.bars.has(hwnd) && window.children.is_empty() && window.style & WS_PLACED == 0;
    let activation = &user.desktop.activation;
    if !plain || !activation.focused() || activation.behind() || crate::input::front::topmost_shown(user) {
        return None;
    }
    let before = Before { visible: window.visible(), active: activation.active() == Some(hwnd) };
    if before.active {
        return Some((before, None));
    }
    let other = activation.active()?;
    (user.window(other.0)?.thread == window.thread).then_some((before, Some(other)))
}

/// 最上位の `hwnd` の親を NULL にする。
///
/// # 契約
/// - 拒む: [`measured`] の拒む形なら `End`
/// - 後: [`unparent::plan`] の通りの列を始め、デスクトップのハンドルを返す。最後のエラーは 0 @test(sake::guests unparent::the_default_host_matches_windows)
pub(super) fn unparent(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Reply, End> {
    const API: &str = "SetParent";
    let thread = ctx.thread();
    let Some((before, other)) = measured(ctx.dll(), hwnd) else { return Err(unsupported(API, User32Case::OtherReparent)) };
    let plan = unparent::plan(before);
    let rect = seq::position(ctx.dll().window(hwnd.0).ok_or(state("親を外すウィンドウが無い"))?.window);
    let [x, y, ..] = rect;
    let send = |message, wparam| Step::Send(Send::values(hwnd, Words { message, wparam, lparam: 0 }));
    let place = |message, after, rect, flags| Step::Send(Send { hwnd, message, wparam: Param::Value(0), lparam: Param::Pos(WindowPos { hwnd, after, rect, flags }), check: Check::Nothing });
    let after = |active: bool| if active { OTHER_APP_WINDOW } else { 0 };
    let mut steps = vec![Step::Succeed];
    if let Some(Flags { changing, changed }) = plan.hide {
        steps.extend([send(WM_SHOWWINDOW, 0), place(WM_WINDOWPOSCHANGING, after(before.active), [0; 4], changing), Step::Effect(Effect::Hide(hwnd)), place(WM_WINDOWPOSCHANGED, after(before.active), rect, changed)]);
        if before.active {
            // 隠れたウィンドウは入力の状態の窓を閉じ、フォーカスを失っても閉じた知らせを送らない (guest/unparent.golden)。
            steps.extend([Step::Effect(Effect::StatusClose(hwnd)), Step::Unfocus]);
        }
    }
    steps.push(place(WM_WINDOWPOSCHANGING, 0, [x, y, 0, 0], MOVE_FLAGS));
    if let Some(other) = other {
        steps.extend(yield_steps(other, hwnd));
        steps.extend([Step::Effect(Effect::Raise(hwnd)), place(WM_WINDOWPOSCHANGING, OTHER_APP_WINDOW, [0; 4], SWP_ZORDER)]);
        steps.extend(take_steps(other, hwnd));
    }
    if let Some(Flags { changing, changed }) = plan.show {
        steps.extend([send(WM_SHOWWINDOW, 1), place(WM_WINDOWPOSCHANGING, OTHER_APP_WINDOW, [0; 4], changing), Step::Effect(Effect::ShowInPlace(hwnd)), Step::Effect(Effect::Raise(hwnd))]);
        steps.extend(crate::input::quiet::painting(hwnd));
        steps.push(place(WM_WINDOWPOSCHANGED, OTHER_APP_WINDOW, rect, changed));
    }
    seq::run(ctx, thread, steps, Done::Value(crate::desktop::DESKTOP))
}
