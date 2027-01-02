//! ゲストのクラスのウィンドウの子に、CreateWindowExA で作る Static とボタン。
//!
//! Windows 実機 (guest/bootdlg.golden・guest/ctlpaint.golden): 子は渡した様式のまま (拡張の様式は 0) 親のクライアントの座標に
//! できる。プロセスでそのクラスの最初のウィンドウを作ると最後のエラーが 0 になり、他は変わらない。できた後で親へ
//! WM_PARENTNOTIFY (下位 WM_CREATE、上位は番号) を送り、答えを使わずに子を返す。

use sake_user32_core::control::calc::child_rect;
use sake_geom::{Point, Size};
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
use sake::text::Wide;
use crate::Encoding;
use crate::seq::Effect;
use super::super::api::{WM_CREATE, send};
use sake_user32_core::template::ItemClass;
use super::super::dialog::{Shape, child_edge, inset, insert};
use super::super::family::Family;
use super::super::child::{WM_PARENTNOTIFY, notify};
use super::super::{Hwnd, Role};
use super::{Control, Kind};
use super::super::seq::{self, Done, Send, Step};

/// 名前のキー `key` の、ゲストの作れるコントロールのクラス。
///
/// # 契約
/// - 拒む: STATIC・BUTTON・EDIT・COMBOBOX の他は `None`
/// - 後: そのクラス @test(sake::guests ctlpaint::the_default_host_matches_windows)
#[must_use]
pub(crate) const fn class_of(key: &[u8]) -> Option<ItemClass> {
    match key {
        b"STATIC" => Some(ItemClass::Static),
        b"BUTTON" => Some(ItemClass::Button),
        b"EDIT" => Some(ItemClass::Edit),
        b"COMBOBOX" => Some(ItemClass::ComboBox),
        _ => None,
    }
}

/// CreateWindowExA の引数 `args` の子のコントロールを、クラス `class` で作る。
///
/// # 契約
/// - 拒む: 無い親、ゲストのクラスでない親、別のスレッドの親、見える親の押しボタンと文字の Static の他、クライアントに面積のある WS_CLIPCHILDREN の親の WS_VISIBLE の子、文字の Static・押しボタン・チェックボックス・一行の Edit の他の様式、枠のある様式なら `End`
/// - 後: 子を作り、クラスの最初のウィンドウなら最後のエラーを 0 にし、親へ WM_PARENTNOTIFY を送り、見える親の中の WS_VISIBLE の子は見せてからハンドルを返す (親のクライアントに面積が無い WS_CLIPCHILDREN の親は描き直さない) @test(sake::guests shownctl::the_default_host_matches_windows) @test(sake::guests ctlpaint::the_default_host_matches_windows) @test(sake::guests bootdlg::the_default_host_matches_windows) @test(sake::guests showpopup::the_default_host_matches_windows)
/// - 順序: 子を作る → 最後のエラー → WM_PARENTNOTIFY
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, [u32; 12], &ItemClass) -> Result<Reply, End>)]
pub(crate) fn create_child(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, args: [u32; 12], class: &ItemClass) -> Result<Reply, End> {
    let api = encoding.create_window();
    let [ex_style, _, title, style, x, y, cx, cy, parent, id, instance, _] = args;
    let owner = ctx.dll().window(parent).ok_or(unsupported(api, User32Case::MissingParent))?;
    if owner.thread != ctx.at().thread {
        return Err(unsupported(api, User32Case::OtherThreadParent));
    }
    // 子を切り抜く親は、見えないかクライアントに面積が無ければ描き直すものが無い (guest/showpopup.golden の button、guest/hiddenbar.golden)。
    let clipping = owner.style & super::super::frame::WS_CLIPCHILDREN != 0 && style & super::WS_VISIBLE != 0 && ctx.dll().windows.shown(crate::Hwnd(parent));
    let flat = owner.client().is_empty();
    if !ctx.dll().roles.of(crate::Hwnd(parent)).guest_class() || (clipping && !flat) {
        return Err(unsupported(api, User32Case::ControlParent));
    }
    let origin = Point { x: owner.client().left, y: owner.client().top };
    let shown = ctx.dll().windows.shown(Hwnd(parent));
    // ComboBox は渡した題を持たない (欄の文字は選んだ項目と打った文字。guest/combomake.golden の text)。W 版は ComboBox だけ。
    let combo = *class == ItemClass::ComboBox;
    let text = match (combo, encoding) {
        (true, _) => Wide::default(),
        (false, Encoding::Wide) => return Err(unsupported(api, User32Case::UnmeasuredControlStyle)),
        (false, Encoding::Ansi) => match super::messages::control_text(ctx, api, title)? {
            Ok(text) => super::super::wintext::title(ctx, &text)?,
            Err(reply) => return Ok(reply),
        },
    };
    // 一行の入力欄の WS_EX_CLIENTEDGE は枠だけを足す (Windows 実機 guest/editline.golden の edged)。
    let edge = if ex_style == super::WS_EX_CLIENTEDGE && *class == ItemClass::Edit { ex_style } else { 0 };
    let plan = super::plan(class, Styles { style, ex_style: if edge == 0 { ex_style } else { 0 } }, Surroundings { blank: text.is_empty(), comctl32: false, version6: false }).map_err(|case| unsupported(api, case))?;
    if plan.ex_style != 0 || !matches!(plan.kind, Kind::TextStatic | Kind::FrameStatic | Kind::PushButton { .. } | Kind::OwnerButton | Kind::CheckBox { .. } | Kind::Edit { multiline: false, .. } | Kind::ComboBox { .. }) {
        return Err(unsupported(api, User32Case::UnmeasuredControlStyle));
    }
    if shown && !super::hide::repainted(&plan.kind) {
        return Err(unsupported(api, User32Case::ChildOfVisibleWindow));
    }
    // ComboBox の欄は既定の書体の高さで、渡した高さは開いた一覧の高さになる (guest/combomake.golden)。
    let height = if combo {
        let field = sake_user32_core::control::combofit::field_height(super::super::needs::font_height(ctx, api, 0)?);
        if cy.cast_signed() < field {
            return Err(unsupported(api, User32Case::UnmeasuredControlStyle));
        }
        field.cast_unsigned()
    } else {
        cy
    };
    let window = child_rect(origin, Point { x, y }, Size { width: cx, height });
    if window.right < window.left || window.bottom < window.top {
        return Err(unsupported(api, User32Case::NegativeControlSize));
    }
    let first = plan.class.atom().is_some_and(|atom| !ctx.dll().local.classes.contains_key(&atom));
    let mut kind = plan.kind;
    if let Kind::ComboBox { dropped, .. } = &mut kind {
        *dropped = cy.cast_signed();
    }
    let shape = Shape {
        class: plan.class, style: plan.style, ex_style: edge, window, client: inset(window, child_edge(plan.style, edge)), text,
        family: Family::Child { parent: Hwnd(parent), id }, role: Role::Control(Control::new(kind, 0)),
    };
    let child = insert(ctx, instance, shape)?;
    if encoding == Encoding::Wide {
        ctx.dll_mut().control_mut(child).ok_or(state("作ったコントロールが無い"))?.made_wide = true;
    }
    if combo {
        super::combo::insert_edit(ctx, instance, child, super::combo::InnerEdit { styles: Styles { style: plan.style, ex_style: 0 }, window, text: Wide::default(), font: 0 })?;
    }
    // ComboBox はプロセスの何度目の窓でも最後のエラーが 0 (guest/combomake.golden の create)。
    if first || combo {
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
