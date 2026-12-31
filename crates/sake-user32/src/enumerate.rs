//! 最上位のウィンドウの列挙 (user32 の `EnumWindows`・`EnumThreadWindows`、処理は core)、名前で探す (`FindWindowA`)、ウィンドウの持ち主
//! (`GetWindowThreadProcessId`)、ウィンドウか (`IsWindow`)。
//!
//! `FindWindowA` を Windows 実機 (guest/findwin.golden、一つのクラスの隠れた三つのポップアップ) で測った規則:
//! - クラスは名前 (大文字と小文字を区別しない) かアトム、NULL なら全て。題は NULL なら全て、空の文字列は空の題の
//!   ウィンドウだけ、他は大文字と小文字を区別せずに全体が等しいもの (前の部分だけでは当たらない)。
//! - 当たるウィンドウのうち新しく作ったもの (Z 順の上) を返す。無ければ 0。登録していないクラスでも 0 で、
//!   どの場合も最後のエラーは変えない。
//! - 題の大文字と小文字は、名前の照合と同じ大文字の表 ([`sake::host::fold_unit`]) で UTF-16 の単位ごとに畳んで比べる
//!   (測ったのは ASCII の題)。
//!
//! 列挙の規則は [`sake_user32_core::enumwindows`]。
//!
//! `FindWindowExA` を Windows 実機 (808、guest/comboedit.golden、隠れたダイアログの WM_INITDIALOG の中) で測った規則:
//! - 親の直の子だけを Z 順 (子の並び) に見る (ダイアログから探しても ComboBox の中の Edit は当たらない)。`after` が NULL なら
//!   最初の子から、子なら次の子から。クラスと題は `FindWindowA` と同じ照合で、最初に当たる子を返し、無ければ 0。
//! - 当たっても当たらなくても最後のエラーは変えず、ダイアログの手続きには何も送らない。
//! - CBS_DROPDOWN の ComboBox の子は中の Edit (番号 1001、クラス Edit、題は空) だけ。
//!
//! 測っていない使い方は `Unsupported`。

use sake_user32_core::windowthread::GetWindowThreadProcessId;
use sake::win::ctx::Ctx;
use crate::User;

use super::Hwnd;
use sake::win::api::Api;
use sake_user32_core::enumwindows;
use sake_user32_core::findwindow;

mod catalog;
mod owner;
pub(crate) use catalog::walking;
use owner::threads;

/// 最上位のウィンドウの列挙の関数。
pub static APIS: [Api; 8] = [
    row!(User32, "EnumWindows", narrow step(walking) enumwindows::EnumWindows, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "EnumThreadWindows", narrow step(walking) enumwindows::EnumThreadWindows, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "FindWindowA", pure(finding) findwindow::find_window::<false>, crate::frame::FirstUse::CALLED),
    row!(User32, "FindWindowW", pure(finding) findwindow::find_window::<true>),
    row!(User32, "FindWindowExA", narrow pure(finding) findwindow::find_window_ex::<false>, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "FindWindowExW", narrow pure(finding) findwindow::find_window_ex::<true>, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "GetWindowThreadProcessId", step(threads) GetWindowThreadProcessId),
    row!(User32, "IsWindow", pure(crate::place::states::window_state) sake_user32_core::windowstate::is_window),
];

/// 名前でウィンドウを探す関数の借りる状態。
fn finding<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> findwindow::View<'a> {
    let process = ctx.process();
    let (user, _, core, env) = ctx.layers();
    let user: &User = user;
    let guest = sake::win::step::Guest::new(env, process);
    findwindow::View { windows: &user.windows, facts: user, code_page: core.code_page, guest }
}

impl findwindow::Facts for User {
    fn combo_list_window(&self, hwnd: Hwnd) -> bool {
        self.roles.of(hwnd).combo_list()
    }

    fn edits_text(&self, hwnd: Hwnd) -> bool {
        super::control::edits_text(self.roles.of(hwnd))
    }

    fn class_key(&self, atom: u16) -> Option<&[u8]> {
        self.local.classes.get(&atom).map(|class| &*class.key)
    }

    fn registered(&self, key: &[u8]) -> bool {
        self.local.classes.values().any(|class| *class.key == *key)
    }
}

/// ウィンドウのハンドルが指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// ゲストの作った最上位のウィンドウ。
    TopLevel,
    /// ゲストの作った子のウィンドウ。
    Child,
    /// デスクトップ。
    Desktop,
    /// ゲストの作ったウィンドウの表に無い。
    Missing,
}

/// `hwnd` が指すもの。
///
/// # 契約
/// - 後: 上の通り @test(sake::guests dwmattr::the_default_host_matches_windows)
#[must_use]
pub fn target(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd) -> Target {
    match ctx.dll().window(hwnd.0) {
        Some(window) if window.style & super::family::WS_CHILD != 0 => Target::Child,
        Some(_) => Target::TopLevel,
        None if hwnd.0 == super::desktop::DESKTOP => Target::Desktop,
        None => Target::Missing,
    }
}
