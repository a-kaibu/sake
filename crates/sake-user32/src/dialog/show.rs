//! WM_INITDIALOG の後でダイアログを見せる。手順は [`sake_user32_core::dialog::show`]。

use kome::ThreadId;

use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake_user32_core::dialog::show::{self as plan, Activating, Stage, Start, Woken};

use super::end::step;
use super::modal;
use crate::cases::User32Case;
use crate::input::focus::Behind;
use crate::seq::{self, Done, Step};
use crate::{Family, Hwnd, Role, User};

impl Stage for User {
    fn guest(&self, hwnd: Hwnd) -> bool {
        self.window(hwnd.0).is_some() && *self.roles.of(hwnd) == Role::Guest
    }

    fn ime_host(&self) -> Option<Hwnd> {
        self.desktop.ime_host
    }

    fn guest_class(&self, hwnd: Hwnd) -> bool {
        self.roles.of(hwnd).guest_class()
    }
}

/// 関数の段の並びを、送りの列の段にする。
fn steps(acts: Vec<sake_user32_core::dialog::end::Act>) -> Vec<Step> {
    acts.into_iter().map(step).collect()
}

/// モードレスのダイアログ `hwnd` の WM_INITDIALOG の後: `asked` (答えが 0 でなく EndDialog していない) なら活性にしてから最初の WS_TABSTOP の子へ
/// フォーカスを移し、テンプレートに WS_VISIBLE (`visible`) があれば見せ ([`focused`])、そうでなければ WM_CHANGEUISTATE (UIS_INITIALIZE、0) を
/// 送って `hwnd` を返す。
///
/// # 契約
/// - 拒む: [`crate::input::focus::activate_hidden`] の拒むもの、フォーカスを移さない見えるテンプレート (測っていない)
/// - 後: 上の段の列を始め、終われば `hwnd` を返す @test(sake::guests dlgmodeless::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 列を始めた後で止まる
pub(super) fn modeless(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, asked: bool, visible: bool) -> Result<Reply, End> {
    if asked {
        let owner = match ctx.dll().window(hwnd.0).map(|window| window.family) {
            Some(Family::Owned { owner }) => Some(owner),
            Some(Family::Top | Family::Child { .. }) | None => None,
        };
        // 活性のダイアログが持ち主の子になっていれば、同じ組の間の移り (Windows 実機 guest/dlgmade.golden)。見えるテンプレートでは
        // 測っていないので、その形にしない ([`crate::input::focus::activate_hidden`] が拒む)。
        return match crate::input::focus::hidden::shape(ctx.dll(), hwnd).filter(|_| !visible) {
            Some(shape) => crate::input::focus::hidden::start(ctx, shape, Done::DialogFocus { hwnd, visible, woken: Woken::WithinGroup }),
            None => crate::input::focus::activate_hidden(ctx, hwnd, (owner, Behind::OtherApp), Done::DialogFocus { hwnd, visible, woken: Woken::FromOtherApp }),
        };
    }
    if visible {
        return Err(unsupported("CreateDialogParamA", User32Case::ModelessVisible));
    }
    seq::run(ctx, thread, steps(plan::quiet(hwnd)), Done::Value(hwnd.0))
}

/// 活性にしたモードレスのダイアログ `hwnd` のフォーカスと知らせの列を始める ([`plan::focused`])。
///
/// # 契約
/// - 拒む: WS_TABSTOP の子の無いダイアログなら `End`
/// - 後: 列を始め、終われば `hwnd` を返す @test(sake::guests dlgmodeless::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 列を始めた後で止まる
pub(crate) fn focused(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, visible: bool, woken: Woken) -> Result<Reply, End> {
    let code_page = ctx.core().code_page;
    let acts = plan::focused(ctx.dll(), hwnd, visible, woken, code_page).map_err(|case| unsupported("CreateDialogParamA", case))?;
    seq::run(ctx, thread, steps(acts), Done::Value(hwnd.0))
}

/// ダイアログ `hwnd` を見せて、メッセージの輪に入る ([`plan::start`])。
///
/// # 契約
/// - 拒む: [`plan::start`] の拒むもの
/// - 後: 始め方の列を始め、終われば [`super::modal::begin`] @test(sake::guests dxmenu::the_default_host_matches_windows) @test(sake::guests dlgstart::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 列を始めた後で止まる
pub(crate) fn start(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd) -> Result<Reply, End> {
    let how = plan::start(ctx.dll(), thread, hwnd).map_err(|case| unsupported("DialogBoxParamA", case))?;
    match how {
        Start::Activate { owner, behind } => {
            let behind = match behind {
                Activating::ImeWindow => Behind::ImeWindow,
                Activating::OtherApp => Behind::OtherApp,
            };
            crate::input::focus::activate_hidden(ctx, hwnd, (owner, behind), Done::DialogShow(hwnd))
        }
        Start::TakeOver(acts) => seq::run(ctx, thread, steps(acts), Done::DialogShow(hwnd)),
        Start::Show { mut before, early, after } => {
            if early && modal::take_rendering(ctx, thread, hwnd) {
                before.push(plan::rendering(hwnd));
            }
            before.extend(after);
            seq::run(ctx, thread, steps(before), Done::Modal(hwnd))
        }
    }
}

/// 出した箱の最初の描画の段 ([`plan::painted`])。
///
/// # 契約
/// - 後: 上の順の段 @test(sake::guests dlgowner::the_default_host_matches_windows) @test(sake::guests msgbox::the_default_host_matches_windows)
pub(crate) fn painted(hwnd: Hwnd, children: &[Hwnd]) -> Vec<Step> {
    steps(plan::painted(hwnd, children, None))
}
