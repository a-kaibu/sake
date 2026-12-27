//! ScrollBar クラスのコントロール (システムの色の 3D の棒)。形と塗りの計算は [`sake_user32_core::scrollctl`]。

pub(super) mod track;

use sake::end::End;
use sake::guest::Va;
use sake::win::api::{FALSE, TRUE, unsupported};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::{Reply, state};
use sake_gdi32::Hgdi;
use sake_gdi32::look::Op;
use sake_gdi32::surface::Area;
use sake_geom::{Point, Rect, Size};
use sake_user32_core::scroll::{Range, SIF_ALL, SIZE};
use sake_num::{Absent, Clamped as _, OrAbsent as _};
use sake_user32_core::scrollctl::{Fill, Paint, Shape, caret, fills, gray, pressed_arrow, pressed_page};
use sake_user32_core::scrollctl::press::Held;
use sake_user32_core::template::{ItemClass, Styles};

use super::{Kind, Plan, SystemClass};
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
    // 押している間の描き直しは、押した形を重ねる。
    if let Some(press) = held.press.filter(|press| press.over && press.part != sake_user32_core::scrollctl::Part::Thumb) {
        match pressed_page(shape, range, press.part) {
            Some(Rect { left, top, right, bottom }) => commands.push(Op::Invert(Area { left: i64::from(left), top: i64::from(top), right: i64::from(right), bottom: i64::from(bottom) })),
            None => commands.extend(ops(pressed_arrow(shape, press.part), Hgdi(brush))),
        }
    }
    needs::draw_look(ctx, dc, &commands)?;
    // 塗り直した棒は点いたキャレットを持たないので、今のつまみの中に点け直す。
    super::caret::covered(ctx.dll_mut(), hwnd);
    super::caret::light(ctx, hwnd)
}

/// 棒 `hwnd` のキャレットの矩形。つまみが無ければ空。
pub(super) fn caret_area(user: &User, hwnd: Hwnd) -> Area {
    let rect = bar(user, hwnd).and_then(|(shape, held)| caret(shape, held.range)).absent(Absent::NotFound, Rect::default());
    area(rect)
}

/// 棒 `hwnd` のキャレットを捨てる。GetCaretPos は捨てた後もその位置を答える (guest/scrollmsg.golden の no_tab)。
fn drop_caret(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<(), End> {
    let thread = ctx.thread();
    if !super::caret::holds(ctx.dll(), thread, hwnd) {
        return Ok(());
    }
    let at = caret_area(ctx.dll(), hwnd);
    super::caret::discard(ctx, hwnd)?;
    let carets = &mut ctx.dll_mut().carets;
    carets.show(thread, sake::win::args::Hwnd(hwnd.0), Point { x: i32::clamped(at.left), y: i32::clamped(at.top) });
    carets.destroy(thread);
    Ok(())
}

/// 灰色のキャレット `at` を反転する命令。
pub(super) fn gray_ops(at: Area) -> Vec<Op> {
    let rect = Rect { left: i32::clamped(at.left), top: i32::clamped(at.top), right: i32::clamped(at.right), bottom: i32::clamped(at.bottom) };
    gray(rect).into_iter().map(|pixel| Op::Invert(area(pixel))).collect()
}

/// クライアントの矩形を描く面の矩形にする。
fn area(Rect { left, top, right, bottom }: Rect<i32>) -> Area {
    Area { left: i64::from(left), top: i64::from(top), right: i64::from(right), bottom: i64::from(bottom) }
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

/// SB_CTL を扱う関数の相手の棒。
fn named(ctx: &Ctx<'_, '_, User>, api: &'static str, (hwnd, bar_of): (Hwnd, u32)) -> Result<(Shape, Held), End> {
    if bar_of != 2 {
        return Err(unsupported(api, User32Case::ScrollOtherBar));
    }
    bar(ctx.dll(), hwnd).ok_or(unsupported(api, User32Case::ScrollOtherBar))
}

/// 範囲と位置を `range` にし、`redraw` なら描き直して `answer` を返す。
fn place(ctx: &mut Ctx<'_, '_, User>, (hwnd, held): (Hwnd, Held), range: Range, (redraw, answer): (bool, u32)) -> Result<Reply, End> {
    keep(ctx.dll_mut(), hwnd, Held { range, ..held })?;
    let mut steps = if redraw { paint_steps(ctx, hwnd, false)? } else { Vec::new() };
    let thread = ctx.thread();
    // 描き直しはキャレットを隠そうとし、持たなければ ERROR_ACCESS_DENIED が残る (guest/scrollmsg.golden の range・pos)。
    if !steps.is_empty() && !super::caret::holds(ctx.dll(), thread, hwnd) {
        steps.insert(0, Step::Error(WinError::ACCESS_DENIED));
    }
    seq::run(ctx, thread, steps, Done::Value(answer))
}

/// SB_CTL の SetScrollRange。
///
/// # 契約
/// - 拒む: ScrollBar でないウィンドウと SB_CTL でないバー、長さが 31 ビットに収まらない範囲
/// - 後: 範囲を置いて TRUE @test(sake::guests scrollctl::the_default_host_matches_windows) @test(sake::guests scrollmsg::the_default_host_matches_windows)
pub(crate) fn set_range(ctx: &mut Ctx<'_, '_, User>, api: &'static str, at: (Hwnd, u32), (min, max, redraw): (i32, i32, bool)) -> Result<Reply, End> {
    let (_, held) = named(ctx, api, at)?;
    let range = (Range { min, max, ..held.range }).fitted().ok_or(unsupported(api, User32Case::ScrollReversedRange))?;
    place(ctx, (at.0, held), range, (redraw, TRUE))
}

/// SB_CTL の SetScrollPos。
///
/// # 契約
/// - 拒む: ScrollBar でないウィンドウと SB_CTL でないバー
/// - 後: 位置を収めて置き、前の位置を返す @test(sake::guests scrollctl::the_default_host_matches_windows) @test(sake::guests scrollmsg::the_default_host_matches_windows)
pub(crate) fn set_pos(ctx: &mut Ctx<'_, '_, User>, api: &'static str, at: (Hwnd, u32), (pos, redraw): (i32, bool)) -> Result<Reply, End> {
    let (_, held) = named(ctx, api, at)?;
    let range = (Range { pos, ..held.range }).fitted().ok_or(unsupported(api, User32Case::ScrollReversedRange))?;
    place(ctx, (at.0, held), range, (redraw, held.range.pos.cast_unsigned()))
}

/// SCROLLINFO の大きさと mask と範囲。
pub(crate) struct Info {
    /// cbSize。
    pub(crate) size: u32,
    /// fMask。
    pub(crate) mask: u32,
    /// nMin・nMax・nPage・nPos。
    pub(crate) given: Range,
}

/// 番地 `info` の SCROLLINFO を読む。
///
/// # 契約
/// - 後: 読めなければ access violation の答え @test(sake::guests scrollbars::the_default_host_matches_windows) @test(sake::guests scrollctl::the_default_host_matches_windows)
pub(crate) fn read_info(ctx: &mut Ctx<'_, '_, User>, info: u32) -> Result<Result<Info, Reply>, End> {
    Ok(ctx.read_or_raise::<[u32; 7]>(Va::new(info))?.map(|[size, mask, min, max, page, pos, _]| Info { size, mask, given: Range { min: min.cast_signed(), max: max.cast_signed(), page, pos: pos.cast_signed() } }))
}

/// SB_CTL の SetScrollInfo (SIF_ALL)。
///
/// # 契約
/// - 拒む: ScrollBar でないウィンドウと SB_CTL でないバー、大きさが 28 でないか mask が SIF_ALL でない SCROLLINFO
/// - 後: 範囲・ページ・位置を置いて位置を返す。読めない SCROLLINFO は access violation @test(sake::guests scrollctl::the_default_host_matches_windows)
pub(crate) fn set_info(ctx: &mut Ctx<'_, '_, User>, api: &'static str, at: (Hwnd, u32), (info, redraw): (u32, bool)) -> Result<Reply, End> {
    let (_, held) = named(ctx, api, at)?;
    let Info { size, mask, given } = match read_info(ctx, info)? {
        Ok(read) => read,
        Err(reply) => return Ok(reply),
    };
    if size != SIZE || mask != SIF_ALL {
        return Err(unsupported(api, User32Case::ScrollOtherCall));
    }
    let range = given.fitted().ok_or(unsupported(api, User32Case::ScrollReversedRange))?;
    place(ctx, (at.0, held), range, (redraw, range.pos.cast_unsigned()))
}

/// SB_CTL の GetScrollPos。
///
/// # 契約
/// - 拒む: ScrollBar でないウィンドウと SB_CTL でないバー
/// - 後: 今の位置 @test(sake::guests scrollctl::the_default_host_matches_windows)
pub(crate) fn position(ctx: &Ctx<'_, '_, User>, api: &'static str, at: (Hwnd, u32)) -> Result<Reply, End> {
    Ok(Reply::Return(named(ctx, api, at)?.1.range.pos.cast_unsigned()))
}

/// SB_CTL の GetScrollRange。
///
/// # 契約
/// - 拒む: ScrollBar でないウィンドウと SB_CTL でないバー
/// - 後: 最小と最大を書いて TRUE。書けなければ access violation で FALSE にはしない @test(sake::guests scrollctl::the_default_host_matches_windows)
pub(crate) fn range(ctx: &mut Ctx<'_, '_, User>, api: &'static str, at: (Hwnd, u32), (min, max): (Va, Va)) -> Result<Reply, End> {
    let held = named(ctx, api, at)?.1;
    for (to, value) in [(min, held.range.min), (max, held.range.max)] {
        if let Err(reply) = ctx.write_or_raise(to, &value.to_le_bytes())? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(if held.range.max >= held.range.min { TRUE } else { FALSE }))
}
