//! 子のダイアログ (WS_CHILD と DS_CONTROL のテンプレートの CreateDialogParamA)。
//!
//! Windows 実機の順 (guest/dlgtemplatechild.golden): 親へ WM_PARENTNOTIFY (下の語は WM_CREATE)、ダイアログへ WM_SETFONT、項目の
//! 子を作り、WM_INITDIALOG (wParam 0)、WS_VISIBLE なら WM_SHOWWINDOW (1)。フォーカスも活性も WM_CHANGEUISTATE も送らない。
//! 様式は DS_3DLOOK を足し、拡張の様式は WS_EX_CONTROLPARENT、位置は親のクライアントの左上からの基準の単位で、枠は無い。

use kome::ThreadId;
use sake::end::End;
use sake::text::Wide;
use sake::win::{Reply, state};
use sake::win::api::unsupported;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;

use crate::cases::User32Case;
use crate::child::{WM_PARENTNOTIFY, notify, show_steps};
use crate::family;
use crate::control::SystemClass;
use crate::seq::{self, Done, Effect, Step};
use crate::then::UserThen;
use crate::{Family, Hwnd, Rect, Role, User};

use super::owner::Opening;
use sake_user32_core::template::Template;
use super::{DialogStep, Mode, Modal, Shape, insert, template_font, units::to_pixels};

/// DS_SETFONT と DS_CONTROL と WS_CHILD (測った子のテンプレートの様式。WS_VISIBLE・DS_3DLOOK・WS_TABSTOP はあってもよい)。
const CHILD_STYLE: u32 = 0x4000_0440;
/// DS_3DLOOK (作ったダイアログは持つので、テンプレートにあってもよい)。
const DS_3DLOOK: u32 = 0x0004;
/// WS_TABSTOP (comctl32 がページのテンプレートに足す。guest/sheetpage.golden)。
const WS_TABSTOP: u32 = 0x0001_0000;
/// WS_EX_CONTROLPARENT。
const WS_EX_CONTROLPARENT: u32 = 0x0001_0000;
/// WM_CREATE (WM_PARENTNOTIFY の下の語)。
const WM_CREATE: u32 = 0x0001;

/// 子のテンプレート `template` を作れる親か確かめる。
///
/// # 契約
/// - 拒む: モーダル、測った様式の他のテンプレート、無い・他のスレッドの・子の親、見える WS_CLIPCHILDREN の親なら `DialogChild`
/// - 後: `parent` のウィンドウ @test(sake::guests dlgtemplatechild::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
pub(super) fn parent_of(ctx: &Ctx<'_, '_, User>, api: &'static str, mode: Mode, template: &Template, parent: Hwnd) -> Result<Hwnd, End> {
    let refused = || unsupported(api, User32Case::DialogChild);
    if mode != Mode::Modeless || template.style & !(super::WS_VISIBLE | DS_3DLOOK | WS_TABSTOP) != CHILD_STYLE {
        return Err(refused());
    }
    let window = ctx.dll().window(parent.0).ok_or_else(refused)?;
    let clips = window.visible() && window.style & crate::frame::WS_CLIPCHILDREN != 0;
    if window.thread != ctx.at().thread || clips || matches!(window.family, Family::Child { .. }) {
        return Err(refused());
    }
    Ok(parent)
}

/// 子のダイアログを作って、親へ WM_PARENTNOTIFY を送る。
///
/// # 契約
/// - 拒む: [`parent_of`] を通らない親、[`template_font`] の拒むものなら `End`
/// - 後: ダイアログを親の子の並びの終わりに作り、親へ WM_PARENTNOTIFY を送る答え @test(sake::guests dlgtemplatechild::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — フォントを作った後で止まる
///
/// 篩型で絞らない: テンプレートはどれでも (写すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &Opening) -> Result<Reply, End>)]
pub(super) fn create(ctx: &mut Ctx<'_, '_, User>, opening: &Opening) -> Result<Reply, End> {
    let Opening { instance, template, owner, dlgproc, param, mode, wide } = opening;
    let parent = owner.ok_or(state("子のダイアログの親が無い"))?;
    let (font, units) = template_font(ctx, template)?;
    let origin = ctx.dll().window(parent.0).map(|window| (window.client().left, window.client().top)).ok_or(state("子のダイアログの親が無い"))?;
    let [x, y, width, height] = to_pixels(
        [i32::from(template.units.x), i32::from(template.units.y), i32::from(template.units.cx), i32::from(template.units.cy)],
        units,
    );
    let left = origin.0.saturating_add(x);
    let top = origin.1.saturating_add(y);
    let window = Rect { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) };
    let modal = Modal { font, units, def_id: 0, focus: None, ended: None, param: *param, owner: None, mode: *mode, wide: *wide, idle_told: false };
    let shape = Shape {
        class: SystemClass::Dialog,
        style: (template.style & !super::WS_VISIBLE) | DS_3DLOOK,
        ex_style: WS_EX_CONTROLPARENT,
        window,
        client: window,
        text: Wide::new(template.title.clone()),
        family: Family::Child { parent, id: 0 },
        role: Role::Dialog(modal),
    };
    let hwnd = insert(ctx, *instance, shape)?;
    let entry = ctx.dll_mut().windows.get_mut(hwnd).ok_or(state("作ったダイアログが無い"))?;
    super::put_word(&mut entry.extra, super::DWLP_DLGPROC, *dlgproc);
    ctx.dll_mut().dialogs.insert(hwnd, template.clone());
    if *wide {
        super::adopt_wide_proc(ctx, hwnd)?;
    }
    crate::api::send(ctx, parent, WM_PARENTNOTIFY, Arg::Value(notify(WM_CREATE, 0)), Arg::Value(hwnd.0), UserThen::Dialog { hwnd, step: DialogStep::Notified }.then())
}

/// WM_INITDIALOG の後で、見えるテンプレートなら見せてダイアログを返す。
///
/// # 契約
/// - 後: `visible` なら [`reveal`] の段で見せて、ダイアログの番号を返す @test(sake::guests dlgtemplatechild::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 送る列を始めて止まる
///
/// 篩型で絞らない: 番号はどの値でも (並べるだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, ThreadId, Hwnd, bool) -> Result<Reply, End>)]
pub(super) fn show(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, visible: bool) -> Result<Reply, End> {
    let steps = if visible { reveal(ctx.dll(), hwnd)? } else { Vec::new() };
    seq::run(ctx, thread, steps, Done::Value(hwnd.0))
}

/// 見えるテンプレートの子のダイアログ `hwnd` を見せる段。
///
/// # 契約
/// - 拒む: [`show_steps`] の拒むもの。子でなければ内部の不変条件の違反
/// - 後: ゲストの子を見せるのと同じ段。画面に見える親の中なら続けて UpdateWindow と同じく、親の更新の領域から子の下を除き、ダイアログと子孫へ WM_PAINT を送る @test(sake::guests dlgtemplatechild::the_default_host_matches_windows) @test(sake::guests dlgpage::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
fn reveal(user: &User, hwnd: Hwnd) -> Result<Vec<Step>, End> {
    let Some(Family::Child { parent, .. }) = user.window(hwnd.0).map(|window| window.family) else {
        return Err(state("子のダイアログの親が無い"));
    };
    let mut steps = show_steps(user, hwnd, parent, "CreateDialogParamA")?;
    if family::shown(user, parent) {
        steps.push(Step::Effect(Effect::ReleaseUnder(hwnd)));
        steps.extend(core::iter::once(hwnd).chain(family::descendants(user, hwnd)).map(Step::Paint));
    }
    Ok(steps)
}
