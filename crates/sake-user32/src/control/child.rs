//! ゲストのクラスのウィンドウの子に、CreateWindowExA で作る Static とボタン。
//!
//! Windows 実機 (guest/bootdlg.golden・guest/ctlpaint.golden): 子は渡した様式のまま (拡張の様式は 0) 親のクライアントの座標に
//! できる。プロセスでそのクラスの最初のウィンドウを作ると最後のエラーが 0 になり、他は変わらない。できた後で親へ
//! WM_PARENTNOTIFY (下位 WM_CREATE、上位は番号) を送り、答えを使わずに子を返す。

use crate::seq::Words;
use sake_user32_core::template::Styles;
use crate::control::Surroundings;
use sake::end::End;
use sake::win::api::unsupported;
use sake::win::callback::{Arg, Then};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::User;
use sake::win::{Reply, state};
use crate::seq::Effect;
use super::super::api::{WM_CREATE, send};
use sake_user32_core::template::ItemClass;
use super::super::dialog::{Shape, child_edge, inset, insert};
use super::super::family::{self, Family};
use super::super::child::{WM_PARENTNOTIFY, notify};
use super::super::{Hwnd, Rect, Role};
use super::{Control, Kind};
use super::super::seq::{self, Done, Send, Step};

/// 名前のキー `key` の、ゲストの作れるコントロールのクラス。
///
/// # 契約
/// - 拒む: STATIC・BUTTON・EDIT の他は `None`
/// - 後: そのクラス @test(sake::guests ctlpaint::the_default_host_matches_windows)
#[must_use]
pub(crate) const fn class_of(key: &[u8]) -> Option<ItemClass> {
    match key {
        b"STATIC" => Some(ItemClass::Static),
        b"BUTTON" => Some(ItemClass::Button),
        b"EDIT" => Some(ItemClass::Edit),
        _ => None,
    }
}

/// 親のクライアントの左上 `origin` からの CreateWindowExA の位置と大きさの、画面の座標の長方形。
///
/// # 契約
/// - 後: 位置と大きさを符号つきで足した長方形 (32 ビットの端で止まる) @test(sake::guests ctlpaint::the_default_host_matches_windows) @test(sake::guests richedit::the_default_host_matches_windows)
#[must_use]
pub(crate) const fn child_rect(origin: (i32, i32), [x, y, cx, cy]: [u32; 4]) -> Rect {
    let left = origin.0.saturating_add(x.cast_signed());
    let top = origin.1.saturating_add(y.cast_signed());
    Rect { left, top, right: left.saturating_add(cx.cast_signed()), bottom: top.saturating_add(cy.cast_signed()) }
}

/// CreateWindowExA の引数 `args` の子のコントロールを、クラス `class` で作る。
///
/// # 契約
/// - 拒む: 無い親、ゲストのクラスでない親、別のスレッドの親、見える親の押しボタンと文字の Static の他、クライアントに面積のある WS_CLIPCHILDREN の親の WS_VISIBLE の子、文字の Static・押しボタン・チェックボックス・一行の Edit の他の様式、枠のある様式なら `End`
/// - 後: 子を作り、クラスの最初のウィンドウなら最後のエラーを 0 にし、親へ WM_PARENTNOTIFY を送り、見える親の中の WS_VISIBLE の子は見せてからハンドルを返す (親のクライアントに面積が無い WS_CLIPCHILDREN の親は描き直さない) @test(sake::guests shownctl::the_default_host_matches_windows) @test(sake::guests ctlpaint::the_default_host_matches_windows) @test(sake::guests bootdlg::the_default_host_matches_windows) @test(sake::guests showpopup::the_default_host_matches_windows)
/// - 順序: 子を作る → 最後のエラー → WM_PARENTNOTIFY
#[flux_rs::spec(fn(&mut Ctx<User>, [u32; 12], &ItemClass) -> Result<Reply, End>)]
pub(crate) fn create_child(ctx: &mut Ctx<'_, '_, User>, args: [u32; 12], class: &ItemClass) -> Result<Reply, End> {
    const API: &str = "CreateWindowExA";
    let [ex_style, _, title, style, x, y, cx, cy, parent, id, instance, _] = args;
    let owner = ctx.dll().window(parent).ok_or(unsupported(API, User32Case::MissingParent))?;
    if owner.thread != ctx.at().thread {
        return Err(unsupported(API, User32Case::OtherThreadParent));
    }
    // 子を切り抜く親は、見えないかクライアントに面積が無ければ描き直すものが無い (guest/showpopup.golden の button、guest/hiddenbar.golden)。
    let clipping = owner.style & super::super::frame::WS_CLIPCHILDREN != 0 && style & super::WS_VISIBLE != 0 && crate::family::shown(ctx.dll(), crate::Hwnd(parent));
    let flat = owner.client().is_empty();
    if !ctx.dll().roles.of(crate::Hwnd(parent)).guest_class() || (clipping && !flat) {
        return Err(unsupported(API, User32Case::ControlParent));
    }
    let origin = (owner.client().left, owner.client().top);
    let shown = family::shown(ctx.dll(), Hwnd(parent));
    let text = match super::messages::control_text(ctx, API, title)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    // 一行の入力欄の WS_EX_CLIENTEDGE は枠だけを足す (Windows 実機 guest/editline.golden の edged)。
    let edge = if ex_style == super::WS_EX_CLIENTEDGE && *class == ItemClass::Edit { ex_style } else { 0 };
    let plan = super::plan(class, Styles { style, ex_style: ex_style ^ edge }, Surroundings { blank: text.is_empty(), comctl32: false, version6: false }).map_err(|case| unsupported(API, case))?;
    if plan.ex_style != 0 || !matches!(plan.kind, Kind::TextStatic | Kind::FrameStatic | Kind::PushButton { .. } | Kind::OwnerButton | Kind::CheckBox { .. } | Kind::Edit { multiline: false, .. }) {
        return Err(unsupported(API, User32Case::UnmeasuredControlStyle));
    }
    if shown && !super::hide::repainted(&plan.kind) {
        return Err(unsupported(API, User32Case::ChildOfVisibleWindow));
    }
    let window = child_rect(origin, [x, y, cx, cy]);
    if window.right < window.left || window.bottom < window.top {
        return Err(unsupported(API, User32Case::NegativeControlSize));
    }
    let first = plan.class.atom().is_some_and(|atom| !ctx.dll().local.classes.contains_key(&atom));
    let shape = Shape {
        class: plan.class, style: plan.style, ex_style: edge, window, client: inset(window, child_edge(plan.style, edge)), text: super::super::wintext::title(ctx, &text)?,
        family: Family::Child { parent: Hwnd(parent), id }, role: Role::Control(Control::new(plan.kind, 0)),
    };
    let child = insert(ctx, instance, shape)?;
    if first {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    if !ctx.dll().windows.contains_key(&Hwnd(parent)) {
        return Err(state("子の親が無い"));
    }
    if shown && style & super::WS_VISIBLE != 0 {
        let mut steps = vec![Step::Send(Send::values(Hwnd(parent), Words { message: WM_PARENTNOTIFY, wparam: notify(WM_CREATE, id), lparam: child.0 }))];
        if clipping {
            steps.push(Step::Effect(Effect::ShowChild(child)));
        } else {
            steps.extend(super::hide::repaint_under(child, Hwnd(parent), window, true));
        }
        let thread = ctx.at().thread;
        return seq::run(ctx, thread, steps, Done::Value(child.0));
    }
    send(ctx, Hwnd(parent), WM_PARENTNOTIFY, Arg::Value(notify(WM_CREATE, id)), Arg::Value(child.0), Then::Value(child.0))
}
