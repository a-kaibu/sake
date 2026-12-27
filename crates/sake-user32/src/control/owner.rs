//! 親が描くボタン (BS_OWNERDRAW)。WM_PAINT と押した形・フォーカスの変化で、親へ WM_CTLCOLORBTN を送ってから WM_DRAWITEM を送る。WM_ERASEBKGND は親のブラシで塗る。
//! 二つの知らせは同じ DC を使う (Windows の BeginPaint の DC と同じ)。

use sake::end::End;
use sake::guest::le_bytes;
use sake::win::ctx::Ctx;
use sake::win::{Reply, state};
use sake_gdi32::Hgdi;
use sake_user32_core::owner::{Face, Item, item_words};
use crate::User;
use super::Kind;
use super::super::derived::paint::Stage;
use super::super::derived::list::Note;
use super::super::seq::{Check, Param, Send, Step};
use super::super::{Family, Hwnd, Role};

/// WM_DRAWITEM。
const WM_DRAWITEM: u32 = 0x002B;
/// ODA_DRAWENTIRE。
pub(super) const ENTIRE: u32 = 1;
/// ODA_SELECT。
pub(super) const SELECT: u32 = 2;
/// ODA_FOCUS。
pub(super) const FOCUS: u32 = 4;

/// ボタン `button` の形が変わった後に描き直す段。
///
/// # 契約
/// - 後: 親が描くボタンは、見えていれば親に描かせる段、他の種類は描き直しの段 @test(sake::guests ownerbutton::the_default_host_matches_windows)
pub(super) fn repaint(user: &User, button: Hwnd, kind: &Kind, action: u32) -> Vec<Step> {
    if !matches!(kind, Kind::OwnerButton) {
        return vec![Step::Repaint(button)];
    }
    if !super::super::family::shown(user, button) {
        return Vec::new();
    }
    vec![Step::Owner { hwnd: button, action, update: false }]
}

/// ボタン `button` の色を親へ問うだけの段 (問いの間だけ DC を貸す)。
///
/// # 契約
/// - 拒む: 親の無いコントロールは内部の不変条件の違反
/// - 後: 親への WM_CTLCOLORBTN 一つ @test(sake::guests ownerbutton::the_default_host_matches_windows)
pub(super) fn color_ask(user: &User, button: Hwnd) -> Result<Step, End> {
    let parent = user.parent_of(button).ok_or(state("描くコントロールの親が無い"))?;
    Ok(Step::Send(Send { hwnd: parent, message: super::super::defproc::WM_CTLCOLORBTN, wparam: Param::ControlDc { control: button, update: false }, lparam: Param::Value(button.0), check: Check::Nothing }))
}

/// ボタン `button` の DC を作り、親へ WM_CTLCOLORBTN と `action` の WM_DRAWITEM を同じ DC で送る段。
///
/// # 契約
/// - 拒む: 子でないボタンは内部の不変条件の違反、DC を作れなければ `End`
/// - 後: 二つの知らせと、画面へ見せて DC を消す段 @test(sake::guests ownerbutton::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — DC を作った後で止まる
pub(crate) fn steps(ctx: &mut Ctx<'_, '_, User>, button: Hwnd, (action, update): (u32, bool)) -> Result<Vec<Step>, End> {
    let dc = super::paint::control_dc(ctx, button, update)?;
    let mut steps = drawn(ctx.dll(), button, action, dc)?;
    steps.push(Step::Derived { hwnd: button, dc, stage: Stage::Shown });
    Ok(steps)
}

/// ボタン `button` の WM_ERASEBKGND: 親の描くボタンは、親の答える WM_CTLCOLORBTN のブラシで全体を塗る。`dc` はメッセージの DC。
///
/// # 契約
/// - 拒む: 親の無いコントロールは内部の不変条件の違反
/// - 後: 親への WM_CTLCOLORBTN を送り、答えのブラシで塗って TRUE @test(sake::guests ownerbutton::the_default_host_matches_windows)
pub(super) fn erased(ctx: &mut Ctx<'_, '_, User>, button: Hwnd, dc: u32) -> Result<Reply, End> {
    let parent = ctx.dll().parent_of(button).ok_or(state("描くコントロールの親が無い"))?;
    let asked = Send { hwnd: parent, message: super::super::defproc::WM_CTLCOLORBTN, wparam: Param::Value(dc), lparam: Param::Value(button.0), check: Check::Fill { hwnd: button, dc } };
    let thread = ctx.thread();
    super::super::seq::run(ctx, thread, vec![Step::Send(asked)], super::super::seq::Done::Value(sake::win::api::TRUE))
}

/// 親へ WM_CTLCOLORBTN と `action` の WM_DRAWITEM を `dc` で送る段。
///
/// # 契約
/// - 拒む: 子でないボタンは内部の不変条件の違反
/// - 後: 二つの知らせの段 @test(sake::guests ownerbutton::the_default_host_matches_windows)
fn drawn(user: &User, button: Hwnd, action: u32, dc: Hgdi) -> Result<Vec<Step>, End> {
    let Some(Family::Child { parent, id }) = user.window(button.0).map(|window| window.family) else { return Err(state("子でない親の描くボタン")) };
    let asked = Send { hwnd: parent, message: super::super::defproc::WM_CTLCOLORBTN, wparam: Param::Value(dc.0), lparam: Param::Value(button.0), check: Check::Nothing };
    let item = Send { hwnd: parent, message: WM_DRAWITEM, wparam: Param::Value(id), lparam: Param::Item(Note::Button { button, action, dc }), check: Check::Nothing };
    Ok(vec![Step::Send(asked), Step::Send(item)])
}

/// ボタン `button` の DRAWITEMSTRUCT のバイト。`dc` は貸した DC。
///
/// # 契約
/// - 拒む: 子のコントロールでないウィンドウは内部の不変条件の違反
/// - 後: いまの押した形・使えるか・フォーカスを写した構造体 @test(sake::guests ownerbutton::the_default_host_matches_windows)
pub(crate) fn item_bytes(user: &User, (button, action): (Hwnd, u32), dc: Hgdi) -> Result<Vec<u8>, End> {
    let window = user.window(button.0).ok_or(state("描くボタンが無い"))?;
    let (Family::Child { id, .. }, Role::Control(control)) = (window.family, user.roles.of(button)) else { return Err(state("子のコントロールでないボタン")) };
    let focused = user.queues.get(&window.thread).is_some_and(|queue| queue.focus.hwnd() == Some(button));
    let face = Face { pressed: control.pressed, disabled: window.style & super::super::family::WS_DISABLED != 0, focused };
    Ok(le_bytes(&item_words(Item { id, action, face, window: button.0, dc: dc.0, size: window.client().size() })))
}
