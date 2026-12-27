//! ウィンドウの家族 (親と子): GetWindow・GetDlgCtrlID・GetClassNameA・MapWindowPoints・IsWindowEnabled・
//! EnableWindow と、子のウィンドウの並び・座標・見え方の規則。
//!
//! 子のウィンドウはダイアログ ([`super::dialog`]) が作る。子の並び ([`super::Window::children`]) は Z 順の上からで、
//! Windows 実機 (guest/dialog.golden) の GW_CHILD・GW_HWNDNEXT はテンプレートの項目の順に辿る。子の長方形も親と同じ
//! 画面の座標で持つ。子は自分の WS_VISIBLE と、親から上の全てが見えるときだけ見える (IsWindowVisible)。

use crate::seq::Words;
use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake::end::End;
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, FALSE, TRUE, unsupported};
use sake::win::args::{Bool32, DataLength, Number};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;
use sake::win::{Reply, state};
use super::seq::{Done, Effect, Send, Step};
use super::{Encoding, Hwnd};

/// ウィンドウの家族の中の位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Family {
    /// 親の無いウィンドウ (持ち主も無い)。
    #[save(1)]
    Top,
    /// 親の無い、持ち主のあるウィンドウ (WS_CHILD の無い様式で hWndParent を渡したもの)。
    #[save(2)]
    Owned {
        /// 持ち主 (子でないウィンドウ)。
        #[save(1)]
        owner: Hwnd,
    },
    /// 子のウィンドウ (WS_CHILD)。
    #[save(3)]
    Child {
        /// 親。
        #[save(1)]
        parent: Hwnd,
        /// 子の番号 (GWL_ID)。
        #[save(2)]
        id: u32,
    },
}

/// ウィンドウの手続きの持ち主。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Role {
    /// ゲストが登録したクラスのウィンドウ。
    #[save(1)]
    Guest,
    /// システムのクラスの手続きを受け継いだゲストのクラスのウィンドウ (元の手続きが WM_NCCREATE を受けた後、[`super::derived`])。
    #[save(2)]
    Derived(#[save(1)] Box<super::derived::Derived>),
    /// システムのコントロール (手続きはホストの [`super::control`])。
    #[save(3)]
    Control(#[save(1)] super::control::Control),
    /// ダイアログ (クラス #32770、手続きはホストの DefDlgProcA)。
    #[save(4)]
    Dialog(#[save(1)] super::dialog::Modal),
    /// 動画を映すウィンドウ (クラス VideoRenderer、持ち主は動画のスレッド、[`super::screen`])。
    #[save(5)]
    Screen,
}

impl Role {
    /// ゲストが登録したクラスのウィンドウか (システムのクラスの手続きを受け継いだものも)。
    ///
    /// # 契約
    /// - 後: `Guest` と `Derived` なら真 @test(sake::guests richview::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> bool)]
    pub const fn guest_class(&self) -> bool {
        match self {
            Role::Guest | Role::Derived(_) => true,
            Role::Control(_) | Role::Dialog(_) | Role::Screen => false,
        }
    }

    /// Windows ではコンボボックスの開く一覧 (クラス ComboLBox) を親の無いウィンドウで持つもの。
    ///
    /// # 契約
    /// - 後: 一覧をウィンドウにしないシステムのコンボボックスと、COMBOBOX を受け継いだ欄の一覧のウィンドウなら真 @test(sake-user32 family::tests::combo_lists_are_told_apart)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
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

/// 家族の関数。
pub static APIS: [Api; 8] = [
    row!(User32, "SetParent", super::reparent::set_parent),
    row!(User32, "GetWindow", portable get_window),
    row!(User32, "GetDlgCtrlID", portable get_dlg_ctrl_id),
    row!(User32, "GetClassNameA", portable get_class_name_a),
    row!(User32, "GetClassNameW", portable get_class_name_w),
    row!(User32, "MapWindowPoints", portable map_window_points),
    row!(User32, "IsWindowEnabled", portable is_window_enabled),
    row!(User32, "EnableWindow", portable enable_window),
];

/// WS_DISABLED。
pub(super) const WS_DISABLED: u32 = 0x0800_0000;
/// WS_CHILD。
pub(super) const WS_CHILD: u32 = 0x4000_0000;
/// WM_ENABLE。
pub(super) const WM_ENABLE: u32 = 0x000A;
/// WM_CANCELMODE。
pub(super) const WM_CANCELMODE: u32 = 0x001F;

/// GetWindow の GW_HWNDFIRST。
const GW_HWNDFIRST: u32 = 0;
/// GW_HWNDLAST。
const GW_HWNDLAST: u32 = 1;
/// GW_HWNDNEXT。
const GW_HWNDNEXT: u32 = 2;
/// GW_HWNDPREV。
const GW_HWNDPREV: u32 = 3;
/// GW_OWNER。
const GW_OWNER: u32 = 4;
/// GW_CHILD。
const GW_CHILD: u32 = 5;

/// 子の並び `siblings` の中の `hwnd` から、GetWindow の `cmd` (GW_HWNDFIRST・GW_HWNDLAST・GW_HWNDNEXT・GW_HWNDPREV) が指す兄弟。
///
/// # 契約
/// - 拒む: `hwnd` が並びに無いか、兄弟を指さない `cmd` なら `NotSibling`
/// - 後: 最初・最後・次・前の兄弟 (無ければ `Ok(None)`) @test(sibling_steps_follow_the_child_order) @kani(user_family_sibling_step)
///
/// 篩型で絞らない: 番号はどの値でも (並びを引くだけ)
pub(super) fn sibling(siblings: &[Hwnd], hwnd: Hwnd, cmd: u32) -> Result<Option<Hwnd>, NotSibling> {
    let at = siblings.iter().position(|entry| *entry == hwnd).ok_or(NotSibling)?;
    match cmd {
        GW_HWNDFIRST => Ok(siblings.first().copied()),
        GW_HWNDLAST => Ok(siblings.last().copied()),
        GW_HWNDNEXT => Ok(at.checked_add(1).and_then(|next| siblings.get(next)).copied()),
        GW_HWNDPREV => Ok(at.checked_sub(1).and_then(|prev| siblings.get(prev)).copied()),
        _ => Err(NotSibling),
    }
}

/// [`sibling`] が兄弟を辿れない (`hwnd` が並びに無いか、兄弟を指さない番号)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct NotSibling;

/// 親の語 (GetWindowLongA の GWL_HWNDPARENT の答え)。
///
/// # 契約
/// - 後: 子は親の番号、持ち主のあるウィンドウは持ち主の番号 (guest/ownedpop.golden の long_parent、guest/dlgowner.golden の parent・hwndparent)、どちらも無ければ 0 (Windows 実機 guest/dialog.golden の dlg.parent) @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests dlgowner::the_default_host_matches_windows) @test(sake::guests ownedpop::the_default_host_matches_windows) @kani(user_family_long_words)
///
/// 篩型で絞らない: 番号はどの値でも (写すだけ)
#[must_use]
pub(super) const fn parent_word(family: Family) -> u32 {
    match family {
        Family::Child { parent, .. } => parent.0,
        Family::Owned { owner } => owner.0,
        Family::Top => 0,
    }
}

/// GetParent の答え: 様式 `style` のウィンドウの親か持ち主。
///
/// # 契約
/// - 後: 子は親の番号。持ち主のあるウィンドウは、WS_POPUP なら持ち主の番号 (Windows 実機 guest/ownedpop.golden の parent)、重なるウィンドウなら 0。どちらも無ければ 0 @test(sake::guests ownedpop::the_default_host_matches_windows) @kani(user_family_get_parent)
///
/// 篩型で絞らない: 番号と様式はどの値でも (写すだけ)
#[must_use]
pub(super) const fn parent_answer(family: Family, style: u32) -> u32 {
    match family {
        Family::Owned { owner } => {
            if style & super::frame::WS_POPUP == 0 { 0 } else { owner.0 }
        }
        Family::Child { .. } | Family::Top => parent_word(family),
    }
}

/// GetWindow の GW_OWNER の答え。
///
/// # 契約
/// - 拒む: 持ち主が無ければ `None`
/// - 後: 持ち主のあるウィンドウは持ち主、子と持ち主の無いウィンドウは `None` (Windows 実機 guest/ownedpop.golden の owner) @test(sake::guests ownedpop::the_default_host_matches_windows) @kani(user_family_get_parent)
///
/// 篩型で絞らない: 番号はどの値でも (写すだけ)
#[must_use]
pub(super) const fn owner(family: Family) -> Option<Hwnd> {
    match family {
        Family::Owned { owner } => Some(owner),
        Family::Child { .. } | Family::Top => None,
    }
}

/// 番号の語 (GetWindowLongA の GWL_ID と GetDlgCtrlID の答え)。
///
/// # 契約
/// - 後: 子はその番号、親の無いウィンドウは 0 (Windows 実機 guest/dialog.golden の ctrlid.dlg) @test(sake::guests dialog::the_default_host_matches_windows) @kani(user_family_long_words)
///
/// 篩型で絞らない: 番号はどの値でも (写すだけ)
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

/// WS_DISABLED を `disabled` に合わせた様式 (EnableWindow)。
///
/// # 契約
/// - 後: `disabled` なら WS_DISABLED を足し、他は外す。他のビットは変えない @test(sake::guests dialog::the_default_host_matches_windows) @kani(user_window_disabled_style)
///
/// 篩型で絞らない: 様式はどの値でも (ビットを替えるだけ)
#[must_use]
pub(super) const fn disabled_style(style: u32, disabled: bool) -> u32 {
    if disabled { style | WS_DISABLED } else { style & !WS_DISABLED }
}

/// IsWindowEnabled の答え。
///
/// # 契約
/// - 後: WS_DISABLED が無ければ TRUE、あれば FALSE (Windows 実機 guest/dialog.golden の enable.off・enable.on) @test(sake::guests dialog::the_default_host_matches_windows) @kani(user_window_disabled_style)
///
/// 篩型で絞らない: 様式はどの値でも (ビットを見るだけ)
#[must_use]
pub(super) const fn enabled_answer(style: u32) -> u32 {
    if style & WS_DISABLED == 0 { TRUE } else { FALSE }
}

/// GetClassNameA が書くバイト: 名前を `room` バイトまでで切り、NUL を足す。
///
/// # 契約
/// - 後: 名前の先頭の min(長さ, `room`) バイトと NUL (Windows 実機 guest/dialog.golden の dlg.class) @test(sake::guests dialog::the_default_host_matches_windows) @kani(user_class_name_clipped)
///
/// 篩型で絞らない: 長さはどの値でも (切るだけ)
#[must_use]
pub(super) fn clipped_name(name: &[u8], room: usize) -> Vec<u8> {
    let mut bytes: Vec<u8> = name.iter().take(room).copied().collect();
    bytes.push(0);
    bytes
}

/// 家族の位置 `family` のウィンドウが、WM_MOVE や WINDOWPOS の座標の元にする点 (画面の座標)。
///
/// # 契約
/// - 拒む: 子の親が無ければ `None`
/// - 後: 子は親のクライアントの左上、他は画面の左上 @test(sake::guests childmove::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らず、親の座標はどの値でも (写すだけ)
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
///
/// 篩型で絞らない: 座標はどの値でも (引くだけ)
pub(super) fn relative(user: &User, family: Family, rect: super::Rect) -> Option<super::Point> {
    origin(user, family).map(|origin| super::Point { x: rect.left.wrapping_sub(origin.x), y: rect.top.wrapping_sub(origin.y) })
}

/// ウィンドウ `hwnd` の子に、WS_VISIBLE のゲストのクラスのウィンドウがあるか (コントロールの描き直しは [`super::control`] が扱う)。
///
/// # 契約
/// - 後: 上の答え。無いウィンドウは偽 @test(sake::guests childdlg::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
pub(super) fn has_shown_guest_child(user: &User, hwnd: Hwnd) -> bool {
    let Some(window) = user.windows.get(&hwnd) else { return false };
    for child in &window.children {
        if user.windows.get(child).is_some_and(|child| child.visible() && child.role.guest_class()) {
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
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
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
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[must_use]
pub(super) fn holds_focus(user: &User, hwnd: Hwnd) -> bool {
    let focus = user.window(hwnd.0).and_then(|window| user.queues.get(&window.thread)).and_then(|queue| queue.focus.hwnd());
    focus.is_some_and(|focus| ascend(user, focus, |at, _| at == hwnd).1)
}

/// `hwnd` の子孫 (子、その子… を Z 順の上から深さ優先に、親を子より先に)。
///
/// # 契約
/// - 後: 子孫を親が先の深さ優先の順に並べたもの (`hwnd` は含まない) @test(sake::guests dialog::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
pub(super) fn descendants(user: &User, hwnd: Hwnd) -> Vec<Hwnd> {
    let mut found = Vec::new();
    let mut pending: Vec<Hwnd> = Vec::new();
    if let Some(window) = user.windows.get(&hwnd) {
        push_reversed(&mut pending, &window.children);
    }
    while let Some(next) = pending.pop() {
        found.push(next);
        if let Some(window) = user.windows.get(&next) {
            push_reversed(&mut pending, &window.children);
        }
    }
    found
}

/// `hwnd` の子孫のうち、`hwnd` が見えれば見えるもの (親が先)。
///
/// # 契約
/// - 後: `hwnd` までの全ての親と自分が見える子孫を、[`descendants`] の順に並べたもの @test(sake::guests dxmenu::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
pub(super) fn visible_descendants(user: &User, hwnd: Hwnd) -> Vec<Hwnd> {
    let mut seen: Vec<Hwnd> = Vec::new();
    for child in descendants(user, hwnd) {
        let above = user.parent_of(child).is_some_and(|parent| parent == hwnd || seen.contains(&parent));
        if above && user.window(child.0).is_some_and(super::Window::visible) {
            seen.push(child);
        }
    }
    seen
}

/// `hwnd` の描いたものが上に載る、画面に見える子孫 (WS_CLIPCHILDREN のウィンドウの子から先は含まない) を、[`descendants`] の順に。
///
/// # 契約
/// - 後: `hwnd` から WS_CLIPCHILDREN の無い見えるウィンドウだけを通って届く、見える子孫 (`hwnd` は含まない)。無いウィンドウなら空 @test(sake::guests clipchild::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
pub(super) fn overdrawn(user: &User, hwnd: Hwnd) -> Vec<Hwnd> {
    let mut found = Vec::new();
    let mut pending: Vec<Hwnd> = vec![hwnd];
    while let Some(next) = pending.pop() {
        let Some(window) = user.windows.get(&next).filter(|window| window.visible()) else { continue };
        if next != hwnd {
            found.push(next);
        }
        if window.style & super::frame::WS_CLIPCHILDREN == 0 {
            push_reversed(&mut pending, &window.children);
        }
    }
    found
}

/// 子の並び `children` を後ろから `pending` に積む (積んだ山から取り出すと前の子から出る)。
///
/// # 契約
/// - 後: `pending` の後ろに `children` を逆の順に足した @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: pending
///
/// 篩型で絞らない: 長さはどの値でも (写すだけ)
#[flux_rs::spec(fn(&mut Vec<Hwnd>, &[Hwnd]))]
fn push_reversed(pending: &mut Vec<Hwnd>, children: &[Hwnd]) {
    let mut index = children.len();
    while let Some(previous) = index.checked_sub(1) {
        index = previous;
        if let Some(&child) = children.get(index) {
            pending.push(child);
        }
    }
}

/// `hwnd` の、同じ親の中の次の兄弟。親の無いウィンドウか、最後の子なら `None`。
///
/// # 契約
/// - 後: 親の子の並びで `hwnd` の次 @test(sake::guests destroynest::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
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
/// - 変える: user
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
pub(super) fn unlink(user: &mut User, hwnd: Hwnd) {
    if let Some(Family::Child { parent, .. }) = user.windows.get(&hwnd).map(|window| window.family)
        && let Some(parent) = user.windows.get_mut(parent)
    {
        parent.children.retain(|child| *child != hwnd);
    }
}

/// ウィンドウ `hwnd` が見えるか: 自分と親から上の全てが見える。
///
/// # 契約
/// - 後: 無いウィンドウは偽。他は自分と全ての先祖が見えれば真 @test(sake::guests dialog::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
pub(crate) fn shown(user: &User, hwnd: Hwnd) -> bool {
    let mut at = hwnd;
    loop {
        match shown_step(user.windows.get(&at).map(|window| (window.visible(), window.family))) {
            Shown::Yes => return true,
            Shown::No => return false,
            Shown::Up(parent) => at = parent,
        }
    }
}

/// [`shown`] の一段の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shown {
    /// 見える。
    Yes,
    /// 見えない。
    No,
    /// 親を見る。
    Up(Hwnd),
}

/// [`shown`] の一段: ウィンドウ (見えるか、家族の位置) から、見えるか・見えないか・親を見るか。
///
/// # 契約
/// - 後: 無いか隠れていれば `No`、見える親の無いウィンドウは `Yes`、見える子は親を見る `Up` (Windows 実機 guest/dialog.golden の dlg.visible と子の visible) @test(sake::guests dialog::the_default_host_matches_windows) @kani(user_family_shown_step)
///
/// 篩型で絞らない: 整数を受け取らない
#[must_use]
pub(super) const fn shown_step(window: Option<(bool, Family)>) -> Shown {
    match window {
        None | Some((false, _)) => Shown::No,
        Some((true, Family::Top | Family::Owned { .. })) => Shown::Yes,
        Some((true, Family::Child { parent, .. })) => Shown::Up(parent),
    }
}

/// ウィンドウ `hwnd` のクライアントの左上の画面の座標 (0 はデスクトップの (0, 0))。
///
/// # 契約
/// - 拒む: 無いウィンドウなら `None`
/// - 後: 0 なら (0, 0)、在るウィンドウはクライアントの左上 @test(sake::guests dialog::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
fn client_corner(user: &User, hwnd: u32) -> Option<(i32, i32)> {
    if hwnd == 0 {
        return Some((0, 0));
    }
    user.window(hwnd).map(|window| (window.client().left, window.client().top))
}

/// # 契約
/// - 拒む: GW_ENABLEDPOPUP などの他の指定なら `End`
/// - 後: 最上位のウィンドウの兄弟はこのプログラムの最上位のウィンドウの重なりの順の最初・最後・次・前 (guest/zorder.golden)。子の兄弟は親の子の並びの最初・最後・次・前、GW_CHILD は最初の子、GW_OWNER は [`owner`] (子と持ち主の無いウィンドウは NULL)。無ければ NULL (最後のエラーは変えない)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で NULL @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests dlgowner::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Number)) -> Result<Reply, End>)]
fn get_window(ctx: &mut Ctx<'_, '_, User>, (hwnd, cmd): (Hwnd, Number)) -> Result<Reply, End> {
    const API: &str = "GetWindow";
    let window = match super::api::window_or_fail(ctx, hwnd.0, 0)? {
        Ok(window) => window,
        Err(reply) => return Ok(reply),
    };
    let found = match (cmd.0, window.family) {
        (GW_CHILD, _) => window.children.first().copied(),
        (GW_OWNER, family) => owner(family),
        (GW_HWNDFIRST | GW_HWNDLAST | GW_HWNDNEXT | GW_HWNDPREV, Family::Child { parent, .. }) => {
            let parent = ctx.dll().windows.get(&parent).ok_or(state("子の親が無い"))?;
            sibling(&parent.children, hwnd, cmd.0).map_err(|NotSibling| state("親の子の並びに子が無い"))?
        }
        (GW_HWNDFIRST | GW_HWNDLAST | GW_HWNDNEXT | GW_HWNDPREV, Family::Top | Family::Owned { .. }) => {
            sibling(&ctx.dll().listing(), hwnd, cmd.0).map_err(|NotSibling| state("重なりの順に最上位のウィンドウが無い"))?
        }
        _ => return Err(unsupported(API, User32Case::OtherGetWindowCommand)),
    };
    Ok(Reply::Return(found.map(|found| found.0).absent(Absent::NotFound, 0)))
}

/// # 契約
/// - 拒む: メニューを持つ親の無いウィンドウなら `End`
/// - 後: 子はその番号、親の無いウィンドウは 0 (最後のエラーは変えない)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0 @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd,)) -> Result<Reply, End>)]
fn get_dlg_ctrl_id(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    let window = match super::api::window_or_fail(ctx, hwnd.0, 0)? {
        Ok(window) => window,
        Err(reply) => return Ok(reply),
    };
    if listed(window.family) && window.menu.is_some() {
        return Err(unsupported("GetDlgCtrlID", User32Case::TopLevelMenuAsId));
    }
    Ok(Reply::Return(id_word(window.family)))
}

/// # 契約
/// - 拒む: [`get_class_name`] の拒むもの、W で登録したクラス (A 版の名前への変換を測っていない) なら `End`
/// - 後: [`get_class_name`] の A 版 @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`get_class_name`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Va, DataLength)) -> Result<Reply, End>)]
fn get_class_name_a(ctx: &mut Ctx<'_, '_, User>, args: (Hwnd, Va, DataLength)) -> Result<Reply, End> {
    get_class_name(ctx, "GetClassNameA", Encoding::Ansi, args)
}

/// # 契約
/// - 拒む: [`get_class_name`] の拒むもの、A で登録したクラス (W 版の名前への変換を測っていない) なら `End`
/// - 後: [`get_class_name`] の W 版 @test(sake::guests widewin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`get_class_name`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Va, DataLength)) -> Result<Reply, End>)]
fn get_class_name_w(ctx: &mut Ctx<'_, '_, User>, args: (Hwnd, Va, DataLength)) -> Result<Reply, End> {
    get_class_name(ctx, "GetClassNameW", Encoding::Wide, args)
}

/// # 契約
/// - 拒む: 大きさが 0、関数と文字種の違うクラス、コンボボックスの開く一覧なら `End`
/// - 後: クラスの名前 (登録した綴り) を大きさ -1 単位 (A 版はバイト、W 版は UTF-16 の単位) までの長さで NUL 終わりで書き、書いた長さ (NUL は数えない) を返す。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0。書けなければ access violation @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests widewin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーか名前を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Encoding, (Hwnd, Va, DataLength)) -> Result<Reply, End>)]
fn get_class_name(ctx: &mut Ctx<'_, '_, User>, api: &'static str, encoding: Encoding, (hwnd, buffer, size): (Hwnd, Va, DataLength)) -> Result<Reply, End> {
    let full = if ctx.dll().ime_windows.owner(hwnd.0).is_some() {
        super::imewnd::CLASS
    } else {
        let window = match super::api::window_or_fail(ctx, hwnd.0, 0)? {
            Ok(window) => window,
            Err(reply) => return Ok(reply),
        };
        let atom = window.atom;
        if atom == 0 && window.role.combo_list() {
            return Err(unsupported(api, User32Case::ComboListWindow));
        }
        let class = ctx.dll().local.classes.get(&atom).ok_or(state("ウィンドウのクラスが無い"))?;
        if class.encoding != encoding {
            return Err(unsupported(api, User32Case::WideClassName));
        }
        &class.name
    };
    let room = size.0.checked_sub(1).ok_or(unsupported(api, User32Case::ZeroSizeBuffer))?;
    let name = clipped_name(full, usize::try_from(room).map_err(|_| state("u32 が usize に収まらない"))?);
    let count = u32::try_from(name.len().saturating_sub(1)).map_err(|_| state("写した長さが 32 ビットを超えた"))?;
    let bytes = match encoding {
        Encoding::Ansi => name,
        // W のクラスの名前は ASCII だけを登録するので、バイトがそのまま単位の値になる。
        Encoding::Wide => name.iter().flat_map(|&byte| u16::from(byte).to_le_bytes()).collect(),
    };
    if let Err(reply) = ctx.write_or_raise(buffer, &bytes)? {
        return Ok(reply);
    }
    Ok(Reply::Return(count))
}

/// 点 `count` 個の (x, y) の 32 ビットの組を `dx`・`dy` だけ動かしたバイト。
///
/// # 契約
/// - 後: 各々の x に `dx`、y に `dy` を (折り返して) 足した、同じ長さのバイト @test(points_move_by_the_origin_difference) @kani(user_family_points_moved)
///
/// 篩型で絞らない: 差はどの値でも (折り返して足すだけ)
pub(super) fn moved_points(bytes: &[u8], dx: i32, dy: i32) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let (words, _) = bytes.as_chunks::<4>();
    for (index, word) in words.iter().enumerate() {
        let value = i32::from_le_bytes(*word);
        let delta = if index % 2 == 0 { dx } else { dy };
        out.extend_from_slice(&value.wrapping_add(delta).to_le_bytes());
    }
    out
}

/// MapWindowPoints の点の数の上限 (それを超える数は読まない)。
const POINTS_LIMIT: u32 = 0x1000;

/// # 契約
/// - 拒む: [`POINTS_LIMIT`] を超える点の数なら `End`
/// - 後: 元と先のクライアントの左上の差 (0 はデスクトップ) を点に足して書き、差の x を下位、y を上位の 16 ビットにした値を返す (最後のエラーは変えない)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0。読み書きできなければ access violation @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーか点を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Hwnd, Va, DataLength)) -> Result<Reply, End>)]
fn map_window_points(ctx: &mut Ctx<'_, '_, User>, (from, to, points, count): (Hwnd, Hwnd, Va, DataLength)) -> Result<Reply, End> {
    let at = ctx.at();
    if count.0 > POINTS_LIMIT {
        return Err(unsupported("MapWindowPoints", User32Case::TooManyPoints));
    }
    let Some(start) = client_corner(ctx.dll(), from.0) else { return super::imewnd::missing(ctx, from.0, 0) };
    let Some(end) = client_corner(ctx.dll(), to.0) else { return super::imewnd::missing(ctx, to.0, 0) };
    let dx = start.0.wrapping_sub(end.0);
    let dy = start.1.wrapping_sub(end.1);
    let bytes = match abi::read_vec(ctx.core().process, ctx.env(), points, sake::guest::host_len(count.0.saturating_mul(8))).or_raise(at)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    let moved = moved_points(&bytes, dx, dy);
    if let Err(reply) = ctx.write_or_raise(points, &moved)? {
        return Ok(reply);
    }
    let low = |value: i32| value.cast_unsigned() & 0xFFFF;
    Ok(Reply::Return(low(dy) << 16 | low(dx)))
}

/// # 契約
/// - 拒む: 最後のエラーを書く kome の失敗なら `End`
/// - 後: WS_DISABLED が無ければ TRUE、あれば (IME のウィンドウも) FALSE。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd,)) -> Result<Reply, End>)]
fn is_window_enabled(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    if ctx.dll().ime_windows.owner(hwnd.0).is_some() {
        return Ok(Reply::Return(FALSE));
    }
    match super::api::window_or_fail(ctx, hwnd.0, FALSE)? {
        Ok(window) => Ok(Reply::Return(enabled_answer(window.style))),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: フォーカスを持つウィンドウを止めるなら `End`
/// - 後: 前に止まっていれば TRUE、動いていれば FALSE を返す。止めるなら (前に止まっていても) WM_CANCELMODE を送り、状態が変われば WS_DISABLED を替えて WM_ENABLE (動くか) を送る。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests enabletop::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列の途中で止まる
/// - 順序: (止めるなら WM_CANCELMODE →) 様式を替える → WM_ENABLE
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Bool32)) -> Result<Reply, End>)]
fn enable_window(ctx: &mut Ctx<'_, '_, User>, (hwnd, enable): (Hwnd, Bool32)) -> Result<Reply, End> {
    const API: &str = "EnableWindow";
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
        if !was_disabled && ctx.dll().queues.get(&at.thread).and_then(|queue| queue.focus.hwnd()) == Some(handle) {
            return Err(unsupported(API, User32Case::DisableFocusedControl));
        }
        // WM_CANCELMODE は止まっているウィンドウにも、様式を替える前に送る (Windows 実機 guest/enabletop.golden)。
        let mut steps = vec![send_either(WM_CANCELMODE, 0)];
        if !was_disabled {
            steps.extend([Step::Effect(Effect::Disabled { hwnd: handle, disabled: true }), send_either(WM_ENABLE, FALSE)]);
        }
        steps
    };
    super::seq::run(ctx, at.thread, steps, Done::Value(u32::from(was_disabled)))
}

/// GetMenu の答え: 家族の中の位置 `family` と付けたメニュー `menu` から。
///
/// 子のウィンドウはメニューの欄が子の番号 (Windows 実機 guest/childmenu.golden の getmenu)。
///
/// # 契約
/// - 後: 子のウィンドウは子の番号、他は付けたメニュー (無ければ 0) @kani(user_get_menu_field) @test(sake::guests childmenu::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (写すだけ)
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
