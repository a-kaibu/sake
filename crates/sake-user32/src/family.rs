//! ウィンドウの家族 (親と子): EnableWindow と、子のウィンドウの並び・座標・見え方の規則。表の行のうち尋ねる関数の処理は
//! [`sake_user32_core::inquiry`] にある。
//!
//! 子のウィンドウはダイアログ ([`super::dialog`]) が作る。子の長方形も親と同じ画面の座標で持つ。子は自分の WS_VISIBLE と、
//! 親から上の全てが見えるときだけ見える (IsWindowVisible)。

use crate::seq::Words;
use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake::end::End;
use sake::win::api::{Api, FALSE, TRUE};
use sake::win::args::Bool32;
use sake::win::ctx::Ctx;
use crate::User;
use sake_user32_core::mapping;
pub(super) use sake_user32_core::styles::WS_DISABLED;
pub(super) use sake_user32_core::ancestry::{parent_answer, parent_word};
use sake::win::Reply;
use super::seq::{Done, Effect, Send, Step};
use super::{Encoding, Hwnd};
use crate::frame::FrameEra;

pub(super) use sake_user32_core::window::Family;
pub(super) use sake_user32_core::inquiry::owner;
use sake_user32_core::inquiry::{self, View};
use sake_user32_core::stray::Strays;

/// ウィンドウの手続きの持ち主。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Role {
    /// ゲストが登録したクラスのウィンドウ。
    Guest,
    /// システムのクラスの手続きを受け継いだゲストのクラスのウィンドウ (元の手続きが WM_NCCREATE を受けた後、[`super::derived`])。
    Derived(Box<super::derived::Derived>),
    /// システムのコントロール (手続きはホストの [`super::control`])。
    Control(super::control::Control),
    /// ダイアログ (クラス #32770、手続きはホストの DefDlgProcA)。
    Dialog(super::dialog::Modal),
    /// 動画を映すウィンドウ (クラス VideoRenderer、持ち主は動画のスレッド、[`super::screen`])。
    Screen,
}

impl Role {
    /// ゲストが登録したクラスのウィンドウか (システムのクラスの手続きを受け継いだものも)。
    ///
    /// # 契約
    /// - 後: `Guest` と `Derived` なら真 @test(sake::guests richview::the_default_host_matches_windows)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> bool)]
    pub const fn guest_class(&self) -> bool {
        match self {
            Role::Guest | Role::Derived(_) => true,
            Role::Control(_) | Role::Dialog(_) | Role::Screen => false,
        }
    }

    /// システムの押しボタンのコントロールか。
    ///
    /// # 契約
    /// - 後: 種類が押しボタンのコントロールなら真 @test(sake::guests movebutton::the_default_host_matches_windows)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> bool)]
    pub const fn push_button(&self) -> bool {
        matches!(self, Role::Control(control) if matches!(control.kind, super::control::Kind::PushButton { .. }))
    }

    /// Windows ではコンボボックスの開く一覧 (クラス ComboLBox) を親の無いウィンドウで持つもの。
    ///
    /// # 契約
    /// - 後: 一覧をウィンドウにしないシステムのコンボボックスと、COMBOBOX を受け継いだ欄の一覧のウィンドウなら真 @test(sake-user32 family::tests::combo_lists_are_told_apart)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> bool)]
    pub fn combo_list(&self) -> bool {
        match self {
            Role::Control(control) => matches!(control.kind, super::control::Kind::ComboBox { .. }),
            Role::Derived(derived) => matches!(**derived, super::derived::Derived::DropList),
            Role::Guest | Role::Dialog(_) | Role::Screen => false,
        }
    }
}

// どのウィンドウもこの大きさを持つ (ウィンドウの表の節は十一個分をまとめて取る)。大きな中身の種類は Box に置く。
#[cfg(target_pointer_width = "64")]
const _: () = assert!(core::mem::size_of::<Role>() <= 48);

/// 尋ねる関数の借りる状態。
fn view<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> View<'a> {
    let process = ctx.process();
    let core = ctx.core();
    let (padded, code_page) = (FrameEra::of(core.subsystem_version).map(|era| era == FrameEra::Padded), core.code_page);
    let (user, _, _, env) = ctx.layers();
    let user: &User = user;
    let strays = Strays { combo: &user.inherited, ime: &user.ime_windows };
    View { windows: &user.windows, strays, facts: user, screen: user.desktop.screen(), padded, code_page, guest: sake::win::step::Guest::new(env, process) }
}

impl inquiry::Facts for User {
    fn class(&self, atom: u16) -> Option<(&[u8], Encoding)> {
        self.local.classes.get(&atom).map(|class| (class.name.as_slice(), class.encoding))
    }

    fn encoding(&self, hwnd: Hwnd) -> Option<Encoding> {
        User::encoding(self, hwnd)
    }

    fn combo_list_window(&self, hwnd: Hwnd) -> bool {
        self.roles.of(hwnd).combo_list()
    }

    fn listing(&self) -> Vec<Hwnd> {
        User::listing(self)
    }

    fn active(&self) -> Option<Hwnd> {
        self.desktop.activation.active()
    }
}

/// 家族の関数。
pub static APIS: [Api; 11] = [
    row!(User32, "SetParent", super::reparent::set_parent),
    row!(User32, "GetWindow", pure(view) inquiry::get_window),
    row!(User32, "GetDlgCtrlID", portable ids::get_dlg_ctrl_id, crate::frame::FirstUse::SIZED),
    row!(User32, "GetClassNameA", pure(view) inquiry::get_class_name_a),
    row!(User32, "GetClassNameW", pure(view) inquiry::get_class_name_w),
    row!(User32, "MapWindowPoints", pure(view) inquiry::map_window_points),
    row!(User32, "IsWindowEnabled", pure(view) inquiry::is_window_enabled),
    row!(User32, "EnableWindow", portable enable_window),
    row!(User32, "GetWindowInfo", pure(view) inquiry::info::get_window_info),
    row!(User32, "RealGetWindowClassA", pure(view) inquiry::info::real_get_window_class_a),
    row!(User32, "RealGetWindowClassW", pure(view) inquiry::info::real_get_window_class_w),
];

/// WS_CHILD。
pub(super) const WS_CHILD: u32 = 0x4000_0000;
/// WM_ENABLE。
pub(super) const WM_ENABLE: u32 = 0x000A;
/// WM_CANCELMODE。
pub(super) const WM_CANCELMODE: u32 = 0x001F;

/// 番号の語 (GetWindowLongA の GWL_ID と GetDlgCtrlID の答え)。
///
/// # 契約
/// - 後: 子はその番号、親の無いウィンドウは 0 (Windows 実機 guest/dialog.golden の ctrlid.dlg) @test(sake::guests dialog::the_default_host_matches_windows) @kani(user_family_long_words)
#[must_use]
pub(super) const fn id_word(family: Family) -> u32 {
    match family {
        Family::Child { id, .. } => id,
        Family::Top | Family::Owned { .. } => 0,
    }
}

/// EnumWindows と FindWindowA が見るウィンドウか (親の無いウィンドウだけ。子は親の下に隠れる)。
///
/// # 契約
/// - 後: 親の無いウィンドウ (持ち主があってもよい) なら真 @test(sake::guests dialog::the_default_host_matches_windows) @kani(user_family_long_words)
#[must_use]
pub(super) const fn listed(family: Family) -> bool {
    matches!(family, Family::Top | Family::Owned { .. })
}

/// 家族の位置 `family` のウィンドウが、WM_MOVE や WINDOWPOS の座標の元にする点 (画面の座標)。
///
/// # 契約
/// - 拒む: 子の親が無ければ `None`
/// - 後: 子は親のクライアントの左上、他は画面の左上 @test(sake::guests childmove::the_default_host_matches_windows)
pub(super) fn origin(user: &User, family: Family) -> Option<super::Point> {
    match family {
        Family::Child { parent, .. } => user.window(parent.0).map(|parent| super::Point { x: parent.client().left, y: parent.client().top }),
        Family::Top | Family::Owned { .. } => Some(super::Point { x: 0, y: 0 }),
    }
}

/// 画面の座標の長方形 `rect` の左上の、家族の位置 `family` のウィンドウが WM_MOVE と WINDOWPOS で使う座標。
///
/// # 契約
/// - 拒む: 子の親が無ければ `None`
/// - 後: 子は親のクライアントの左上からの位置 (32 ビットで回る。guest/childwin.golden の WM_MOVE)、他は画面の座標のまま @test(sake::guests childwin::the_default_host_matches_windows)
pub(super) fn relative(user: &User, family: Family, rect: super::Rect) -> Option<super::Point> {
    origin(user, family).map(|origin| mapping::relative(super::Point { x: rect.left, y: rect.top }, origin))
}

/// ウィンドウ `hwnd` の子に、WS_VISIBLE のゲストのクラスのウィンドウがあるか (コントロールの描き直しは [`super::control`] が扱う)。
///
/// # 契約
/// - 後: 上の答え。無いウィンドウは偽 @test(sake::guests childdlg::the_default_host_matches_windows)
pub(super) fn has_shown_guest_child(user: &User, hwnd: Hwnd) -> bool {
    let Some(window) = user.windows.get(&hwnd) else { return false };
    for child in &window.children {
        if user.windows.get(child).is_some_and(super::Window::visible) && user.roles.of(*child).guest_class() {
            return true;
        }
    }
    false
}

/// `hwnd` が持ち主のウィンドウの一つと、その他にもあるか。
///
/// # 契約
/// - 拒む: 持ち主にしたウィンドウが無ければ `None`
/// - 後: 番号の最も小さい、持ち主が `hwnd` のウィンドウと、他にも在れば真 @test(sake::guests ownedpop::the_default_host_matches_windows)
pub(super) fn owned(user: &User, hwnd: Hwnd) -> Option<(Hwnd, bool)> {
    let mut first = None;
    for (candidate, window) in &user.windows {
        if owner(window.family) != Some(hwnd) {
            continue;
        }
        match first {
            None => first = Some(*candidate),
            Some(found) => return Some((found, true)),
        }
    }
    first.map(|found| (found, false))
}

/// `hwnd` から親を辿った先の、親の無いウィンドウと、そこまで (`hwnd` も含む) に `wanted` を満たすものがあるか。
///
/// # 契約
/// - 後: 上の組。無いウィンドウなら自分と偽 @test(sake::guests childnest::the_default_host_matches_windows)
pub(super) fn ascend(user: &User, hwnd: Hwnd, wanted: impl Fn(Hwnd, &super::Window) -> bool) -> (Hwnd, bool) {
    let (mut top, mut found) = (hwnd, false);
    let mut at = Some(hwnd);
    while let Some(hwnd) = at {
        let Some(window) = user.window(hwnd.0) else { break };
        top = hwnd;
        found |= wanted(hwnd, window);
        at = match window.family {
            Family::Child { parent, .. } => Some(parent),
            Family::Top | Family::Owned { .. } => None,
        };
    }
    (top, found)
}

/// `hwnd` かその子孫に、そのスレッドのフォーカスがあるか。
///
/// # 契約
/// - 後: ウィンドウのスレッドのフォーカスから親を辿って `hwnd` に着けば真 @test(sake::guests childnest::the_default_host_matches_windows)
#[must_use]
pub(super) fn holds_focus(user: &User, hwnd: Hwnd) -> bool {
    let focus = user.window(hwnd.0).and_then(|window| user.queues.get(&window.thread)).and_then(|queue| queue.focus.hwnd());
    focus.is_some_and(|focus| ascend(user, focus, |at, _| at == hwnd).1)
}

/// `hwnd` の、同じ親の中の次の兄弟。親の無いウィンドウか、最後の子なら `None`。
///
/// # 契約
/// - 後: 親の子の並びで `hwnd` の次 @test(sake::guests destroynest::the_default_host_matches_windows)
pub(super) fn next_sibling(user: &User, hwnd: Hwnd) -> Option<Hwnd> {
    let Family::Child { parent, .. } = user.windows.get(&hwnd)?.family else { return None };
    let siblings = &user.windows.get(&parent)?.children;
    let at = siblings.iter().position(|child| *child == hwnd)?;
    siblings.get(at.checked_add(1)?).copied()
}

/// 子 `hwnd` を、親の子の並びから外す。
///
/// # 契約
/// - 後: `hwnd` は親の子の並びに無い。`hwnd` から見た親は変わらない @test(sake::guests destroynest::the_default_host_matches_windows)
pub(super) fn unlink(user: &mut User, hwnd: Hwnd) {
    if let Some(Family::Child { parent, .. }) = user.windows.get(&hwnd).map(|window| window.family)
        && let Some(parent) = user.windows.get_mut(parent)
    {
        parent.children.retain(|child| *child != hwnd);
    }
}

/// # 契約
/// - 拒む: フォーカスを持つウィンドウを止めるなら `End`
/// - 後: 前に止まっていれば TRUE、動いていれば FALSE を返す。止めるなら (前に止まっていても) WM_CANCELMODE を送り、状態が変われば WS_DISABLED を替えて WM_ENABLE (動くか) を送る。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests enabletop::the_default_host_matches_windows)
/// - 順序: (止めるなら WM_CANCELMODE →) 様式を替える → WM_ENABLE
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Bool32)) -> Result<Reply, End>)]
fn enable_window(ctx: &mut Ctx<'_, '_, User>, (hwnd, enable): (Hwnd, Bool32)) -> Result<Reply, End> {
    let at = ctx.at();
    let window = match super::api::window_or_fail(ctx, hwnd.0, FALSE)? {
        Ok(window) => window,
        Err(reply) => return Ok(reply),
    };
    let was_disabled = window.style & WS_DISABLED != 0;
    let handle = hwnd;
    // コントロールにも他のウィンドウにも、今の手続きへ送る。送る番号は ControlProc と DefWindowProcA の両方が扱うものだけ。
    let send_either = |message: u32, wparam: u32| Step::Send(Send::values(handle, Words { message, wparam, lparam: 0 }));
    let steps = if enable.0 != 0 {
        if !was_disabled {
            return Ok(Reply::Return(FALSE));
        }
        vec![Step::Effect(Effect::Disabled { hwnd: handle, disabled: false }), send_either(WM_ENABLE, TRUE)]
    } else {
        super::control::enable::disable_steps(ctx, handle, was_disabled)?
    };
    super::seq::run(ctx, at.thread, steps, Done::Value(u32::from(was_disabled)))
}

/// GetMenu の答え: 家族の中の位置 `family` と付けたメニュー `menu` から。
///
/// 子のウィンドウはメニューの欄が子の番号 (Windows 実機 guest/childmenu.golden の getmenu)。
///
/// # 契約
/// - 後: 子のウィンドウは子の番号、他は付けたメニュー (無ければ 0) @kani(user_get_menu_field) @test(sake::guests childmenu::the_default_host_matches_windows)
#[must_use]
pub(super) fn menu_field(family: Family, menu: Option<u32>) -> u32 {
    match family {
        Family::Child { id, .. } => id,
        Family::Top | Family::Owned { .. } => menu.absent(Absent::Unset, 0),
    }
}

#[cfg(test)]
mod tests;
#[cfg(kani)]
mod proofs;

pub(crate) mod ids;
