//! ScrollBar クラスのコントロール (システムの色の 3D の棒)。形と塗りの計算は [`sake_user32_core::scrollctl`]。

mod api;
mod gray;
pub(super) mod track;

use sake::end::End;
use sake::win::api::{TRUE, unsupported};
use sake::win::ctx::Ctx;
use sake::win::{Reply, state};
use sake_gdi32::Hgdi;
use sake_gdi32::look::Op;
use sake_gdi32::surface::Area;
use sake_geom::{Rect, Size};
use sake_user32_core::scroll::Range;
use sake_user32_core::scrollctl::{Fill, Paint, Shape, fills, pressed_arrow, pressed_page};
use sake_user32_core::scrollctl::press::Held;
use sake_user32_core::template::{ItemClass, Styles};

use super::{Kind, Plan, SystemClass};
use gray::drop_caret;
pub(crate) use api::{Info, position, range, read_info, set_info, set_pos, set_range};
pub(super) use gray::{caret_area, gray_ops};
use crate::cases::User32Case;
use crate::seq::{self, Check, Done, Effect, Param, Send, Step};
use crate::syscolor::system_color;
use crate::{Family, Hwnd, Role, User, needs};

/// WM_CTLCOLORSCROLLBAR。
const WM_CTLCOLORSCROLLBAR: u32 = 0x0137;
/// SBS_VERT。
const SBS_VERT: u32 = 0x0001;
/// COLOR_3DFACE。
const FACE: u8 = 15;
/// COLOR_3DSHADOW。
const SHADOW: u8 = 16;
/// COLOR_BTNTEXT。
const TEXT: u8 = 18;
/// COLOR_3DHIGHLIGHT。
const HIGHLIGHT: u8 = 20;
/// COLOR_3DDKSHADOW。
const DARK: u8 = 21;
/// COLOR_3DLIGHT。
const LIGHT: u8 = 22;

/// テンプレートの ScrollBar の項目、または作らないクラスの項目の形。
///
/// # 契約
/// - 拒む: ScrollBar 以外のクラスは `UnmeasuredControlClass`、SBS_HORZ と SBS_VERT の他の様式は `UnmeasuredControlStyle`
/// - 後: 縦か横の棒 @test(sake::guests scrollctl::the_default_host_matches_windows)
pub(super) fn plan(class: &ItemClass, Styles { style, ex_style }: Styles) -> Result<Plan, User32Case> {
    if !matches!(class, ItemClass::ScrollBar) {
        return Err(User32Case::UnmeasuredControlClass);
    }
    if style & !(super::COMMON | SBS_VERT) != 0 {
        return Err(User32Case::UnmeasuredControlStyle);
    }
    Ok(Plan { class: SystemClass::ScrollBar, style, ex_style, kind: Kind::ScrollBar { vertical: style & SBS_VERT != 0, held: Box::new(Held::NEW) } })
}

/// DefWindowProc が WM_CTLCOLORSCROLLBAR に返す、点の模様のブラシ。
///
/// # 契約
/// - 後: いつも同じハンドル @test(sake::guests scrollctl::the_default_host_matches_windows)
pub(crate) fn track_brush(ctx: &mut Ctx<'_, '_, User>) -> u32 {
    ctx.under_mut().track_brush().0
}

/// 棒 `hwnd` の向きと大きさと覚え。
fn bar(user: &User, hwnd: Hwnd) -> Option<(Shape, Held)> {
    let Role::Control(control) = user.roles.of(hwnd) else { return None };
    let Kind::ScrollBar { vertical, ref held } = control.kind else { return None };
    let (width, height) = user.window(hwnd.0)?.client().size();
    let size = Size { width: i32::try_from(width).ok()?, height: i32::try_from(height).ok()? };
    Some((Shape { size, vertical }, **held))
}

/// 棒 `hwnd` の覚えを `held` にする。
fn keep(user: &mut User, hwnd: Hwnd, held: Held) -> Result<(), End> {
    match user.roles.of_mut(hwnd) {
        Some(Role::Control(super::Control { kind: Kind::ScrollBar { held: kept, .. }, .. })) => {
            **kept = held;
            Ok(())
        }
        Some(Role::Control(_) | Role::Guest | Role::Derived(_) | Role::Dialog(_) | Role::Screen) | None => Err(state("ScrollBar の覚えが無い")),
    }
}

/// 塗りを DC の描く命令にする。溝はブラシ `track`。
fn ops(fills: Vec<Fill>, track: Hgdi) -> Vec<Op> {
    let mut ops = Vec::with_capacity(fills.len());
    for (Rect { left, top, right, bottom }, paint) in fills {
        let area = Area { left: i64::from(left), top: i64::from(top), right: i64::from(right), bottom: i64::from(bottom) };
        let color = match paint {
            Paint::Face => FACE,
            Paint::Light => LIGHT,
            Paint::Highlight => HIGHLIGHT,
            Paint::Shadow => SHADOW,
            Paint::Dark => DARK,
            Paint::Text => TEXT,
            Paint::Track => {
                ops.push(Op::Brush(area, track));
                continue;
            }
        };
        ops.push(Op::Fill(area, system_color(color)));
    }
    ops
}

/// 棒 `hwnd` の全体を DC `dc` に描く。溝は親の答えたブラシ `brush` で塗る。
fn draw(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, dc: Hgdi, brush: u32) -> Result<(), End> {
    let Some((shape, held)) = bar(ctx.dll(), hwnd) else { return Ok(()) };
    let disabled = ctx.dll().window(hwnd.0).is_some_and(|window| window.style & super::super::family::WS_DISABLED != 0);
    let range = match held.press {
        Some(press) if press.part == sake_user32_core::scrollctl::Part::Thumb => Range { pos: press.track, ..held.range },
        Some(_) | None => held.range,
    };
    let mut commands = ops(fills(shape, range, disabled), Hgdi(brush));
    // 押している間の描き直しと、押した形が残っている部分は、押した形を重ねる。
    let pressing = held.press.filter(|press| press.over && press.part != sake_user32_core::scrollctl::Part::Thumb).map(|press| press.part);
    for part in held.left.parts().chain(pressing) {
        match pressed_page(shape, range, part) {
            Some(Rect { left, top, right, bottom }) => commands.push(Op::Invert(Area { left: i64::from(left), top: i64::from(top), right: i64::from(right), bottom: i64::from(bottom) })),
            None => commands.extend(ops(pressed_arrow(shape, part), Hgdi(brush))),
        }
    }
    needs::draw_look(ctx, dc, &commands)?;
    // 塗り直した棒は点いたキャレットを持たないので、今のつまみの中に点け直す。
    super::caret::covered(ctx.dll_mut(), hwnd);
    super::caret::light(ctx, hwnd)
}

/// 色の問いの答え `brush` で、ScrollBar は棒を描き、他のコントロールは引き継いだボタンなどの続きにする。
///
/// # 契約
/// - 拒む: 描き方の拒むもの
/// - 後: ScrollBar なら棒の全体を `dc` に描く @test(sake::guests scrollctl::the_default_host_matches_windows) @test(sake::guests ctlpaint::the_default_host_matches_windows)
pub(crate) fn colored(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, dc: Hgdi, brush: u32) -> Result<(), End> {
    if bar(ctx.dll(), hwnd).is_some() {
        return draw(ctx, hwnd, dc, brush);
    }
    crate::derived::paint::colored(ctx, hwnd, dc, brush)
}

/// 見えている棒 `hwnd` を描き直す段: 親へ WM_CTLCOLORSCROLLBAR を送り、答えのブラシで描いて画面へ見せる。
fn paint_steps(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, update: bool) -> Result<Vec<Step>, End> {
    if !super::super::family::shown(ctx.dll(), hwnd) {
        return Ok(Vec::new());
    }
    let Some(Family::Child { parent, .. }) = ctx.dll().window(hwnd.0).map(|window| window.family) else { return Err(state("子でない ScrollBar")) };
    // `update` は WM_PAINT の描き直し。
    if let Some((_, held)) = bar(ctx.dll(), hwnd) {
        keep(ctx.dll_mut(), hwnd, Held { left: held.left.redrawn(update), ..held })?;
    }
    let dc = super::paint::control_dc(ctx, hwnd, update)?;
    let ask = Send { hwnd: parent, message: WM_CTLCOLORSCROLLBAR, wparam: Param::Value(dc.0), lparam: Param::Value(hwnd.0), check: Check::Colored { hwnd, dc } };
    Ok(vec![Step::Send(ask), Step::Derived { hwnd, dc, stage: crate::derived::paint::Stage::Shown }])
}

/// ScrollBar の手続き。
///
/// # 契約
/// - 拒む: 測っていないメッセージ、ScrollBar でないウィンドウ
/// - 後: 描く・押す・知らせる・問いに答える (guest/scrollctl.golden・guest/scrollmsg.golden) @test(sake::guests scrollmsg::the_default_host_matches_windows)
pub(super) fn message(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, (message, wparam, lparam): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ControlProc";
    match message {
        super::super::retrieve::WM_PAINT => {
            let mut steps = paint_steps(ctx, hwnd, true)?;
            steps.extend([Step::Effect(Effect::Validate(hwnd)), Step::Succeed]);
            let thread = ctx.thread();
            seq::run(ctx, thread, steps, Done::Value(0))
        }
        super::super::defproc::WM_ERASEBKGND => Ok(Reply::Return(TRUE)),
        super::super::retrieve::WM_NCHITTEST => Ok(Reply::Return(super::super::retrieve::HTCLIENT)),
        0x0087 => Ok(Reply::Return(1)),
        0x00E1 => Ok(Reply::Return(bar(ctx.dll(), hwnd).ok_or(state("ScrollBar が無い"))?.1.range.pos.cast_unsigned())),
        super::WM_ENABLE => {
            let steps = if super::super::family::shown(ctx.dll(), hwnd) { vec![Step::Effect(Effect::Invalidate(hwnd))] } else { Vec::new() };
            let thread = ctx.thread();
            seq::run(ctx, thread, steps, Done::Value(0))
        }
        0x0201 | 0x0203 => track::down(ctx, hwnd, lparam),
        super::super::family::WM_CANCELMODE => track::cancel(ctx, hwnd),
        0x0007 => {
            super::caret::place(ctx, hwnd);
            // 押している間のキャレットは隠れたまま (guest/scrollmsg.golden の up.drawn)。
            if bar(ctx.dll(), hwnd).is_some_and(|(_, held)| held.press.is_some()) {
                super::caret::hide(ctx, hwnd)?;
            } else {
                super::caret::light(ctx, hwnd)?;
            }
            needs::present(ctx, hwnd);
            Ok(Reply::Return(0))
        }
        0x0008 | 0x0002 => {
            drop_caret(ctx, hwnd)?;
            needs::present(ctx, hwnd);
            Ok(Reply::Return(0))
        }
        0x0030 | 0x0031 | 0x0082 | 0x0200 | 0x0202 | 0x0215 | super::super::seq::WM_IME_SETCONTEXT => Ok(Reply::Return(0)),
        super::super::retrieve::WM_SETCURSOR | super::super::retrieve::WM_MOUSEACTIVATE | super::super::defproc::WM_NCPAINT | super::super::input::WM_WINDOWPOSCHANGING
        | super::super::input::WM_WINDOWPOSCHANGED | super::super::api::WM_NCCALCSIZE | super::super::api::WM_MOVE | super::super::api::WM_SIZE => {
            super::super::defproc::def_window_proc_a(ctx, (hwnd, sake::win::args::MessageNumber(message), sake::win::args::Wparam(wparam), sake::win::args::Lparam(lparam)))
        }
        _ => Err(unsupported(API, User32Case::UnmeasuredControlMessage)),
    }
}
