//! コントロールを描く: 親へ WM_CTLCOLOR* を送り、返ったブラシと DC の色で絵 ([`super::face`]) と文字を置く。
//!
//! Windows 実機 (guest/bootdlg.golden・guest/ctlpaint.golden):
//! - Static とチェックボックスは WM_CTLCOLORSTATIC、押しボタンは WM_CTLCOLORBTN を、wParam に自分の DC、lParam に自分を入れて
//!   親へ送る。親の既定の処理は COLOR_3DFACE のブラシを返す。
//! - 更新の領域を描く WM_PAINT は、送る前の最後のエラーを変えず、終わりに 0 にする。その場で描き直すもの (印・押した形・フォーカス) は
//!   チェックボックスなら最後のエラーを変えず、押しボタンなら描いた後で 0 にする。
//! - 親へ送るとき、Static の DC は WM_SETFONT のフォントを選んであり、ボタンの DC はまだシステムのフォント (ボタンは答えの後で選ぶ)。

use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::gdi32::Hgdi;
use crate::win::gdi32::surface::{Region, Rgb};
use crate::win::user32::User;
use crate::win::state;
use super::super::defproc::{WM_CTLCOLORBTN, WM_CTLCOLORSTATIC};
use super::super::family::{self, Family};
use super::super::seq::{Check, Param, Send, Step};
use super::super::syscolor::system_color;
use super::super::{Hwnd, Role};
use super::face::{Align, Color, Look, Shape};
use super::{Control, Kind, SS_CENTER, SS_RIGHT, SS_TYPEMASK};

/// 絵を描く処理の名前 (止めたときの文)。
const API: &str = "コントロールの描画";

/// 種類 `kind` (様式 `style`) の絵の形。
///
/// # 契約
/// - 拒む: 絵を測っていない種類は `None`
/// - 後: 文字の Static は揃え方、押しボタンは既定か、チェックボックスは印 @test(sake::guests ctlpaint::the_default_host_matches_windows)
///
/// 篩型で絞らない: 様式はどの値でも (ビットを見るだけ)
#[flux_rs::spec(fn(&Kind, u32) -> Option<Shape>)]
const fn shape(kind: &Kind, style: u32) -> Option<Shape> {
    match kind {
        Kind::TextStatic => Some(Shape::Text(match style & SS_TYPEMASK {
            SS_CENTER => Align::Center,
            SS_RIGHT => Align::Right,
            _ => Align::Left,
        })),
        Kind::PushButton { default } => Some(Shape::Push { default: *default }),
        Kind::CheckBox { checked, .. } => Some(Shape::Check { checked: *checked }),
        Kind::ImageStatic { .. } | Kind::EtchedStatic { .. } | Kind::FrameStatic | Kind::Edit { .. } | Kind::ComboBox { .. } | Kind::Progress { .. } | Kind::RichEdit { .. } => None,
    }
}

/// コントロール `hwnd` を描くために親へ送る色のメッセージ。`update` なら更新の領域だけを描いて空にし、他はクライアントの全体を描く。
///
/// # 契約
/// - 拒む: 絵を測っていない種類、WS_DISABLED のコントロール、トップレベルのウィンドウなら `End`
/// - 後: 親への WM_CTLCOLORSTATIC か WM_CTLCOLORBTN (戻ったら [`draw`]) @test(sake::guests ctlpaint::the_default_host_matches_windows)
/// - 失敗: 何も変えない
pub(in crate::win::user32) fn color_message(user: &User, hwnd: Hwnd, update: bool) -> Result<Send, End> {
    let window = user.window(hwnd.0).ok_or(state("描くコントロールが無い"))?;
    let (Family::Child { parent, .. }, Role::Control(control)) = (window.family, &window.role) else {
        return Err(unsupported(API, User32Case::TopLevelControlPaint));
    };
    if window.style & family::WS_DISABLED != 0 {
        return Err(unsupported(API, User32Case::DisabledControlPaint));
    }
    let message = match shape(&control.kind, window.style) {
        Some(Shape::Text(_) | Shape::Check { .. }) => WM_CTLCOLORSTATIC,
        Some(Shape::Push { .. }) => WM_CTLCOLORBTN,
        None => return Err(unsupported(API, User32Case::VisibleControlRepaint)),
    };
    Ok(Send { hwnd: parent, message, wparam: Param::ControlDc { control: hwnd, update }, lparam: Param::Value(hwnd.0), check: Check::Control(hwnd) })
}

/// コントロール `hwnd` の全体をその場で描き直す段。見えていなければ無い。
///
/// # 契約
/// - 拒む: [`color_message`] の拒むもの
/// - 後: 見えていれば色のメッセージの段 (押しボタンは最後のエラーを 0 にする段も)、他は空 @test(sake::guests ctlpaint::the_default_host_matches_windows)
/// - 失敗: 何も変えない
pub(in crate::win::user32) fn repaint_steps(user: &User, hwnd: Hwnd) -> Result<Vec<Step>, End> {
    if !family::shown(user, hwnd) {
        return Ok(Vec::new());
    }
    let send = color_message(user, hwnd, false)?;
    let push = send.message == WM_CTLCOLORBTN;
    let mut steps = vec![Step::Send(send)];
    if push {
        steps.push(Step::Succeed);
    }
    Ok(steps)
}

/// コントロール `hwnd` の DC。`update` なら更新の領域を取り出してそこだけに描く。
///
/// # 契約
/// - 拒む: コントロールが無ければ内部の不変条件の違反。DC を作れなければ `Limit(Objects)`
/// - 後: 新しい DC (Static は WM_SETFONT のフォントを選ぶ)。`update` なら更新の領域は空 @test(sake::guests ctlpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 更新の領域を取り出した後で DC を作れずに止まる
pub(in crate::win::user32) fn control_dc(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, update: bool) -> Result<Hgdi, End> {
    let whole = Region::rect(super::super::seq::window_bounds(ctx, hwnd)?);
    let window = ctx.dll_mut().windows.get_mut(&hwnd).ok_or(state("描くコントロールが無い"))?;
    let font = match &window.role {
        Role::Control(Control { kind: Kind::TextStatic, font, .. }) => *font,
        Role::Control(_) => 0,
        Role::Guest | Role::Derived(_) | Role::Dialog(_) | Role::Screen => return Err(state("コントロールでないウィンドウの DC")),
    };
    let system = if update {
        window.erase = false;
        core::mem::take(&mut window.update)
    } else {
        whole
    };
    let dc = super::super::needs::window_dc(ctx, hwnd, system)?;
    super::super::needs::select_font(ctx, dc, font);
    Ok(dc)
}

/// 親の答え `brush` を受けて、コントロール `hwnd` を DC `dc` に描き、画面へ見せる。
///
/// # 契約
/// - 拒む: COLOR_3DFACE のブラシでない答え、文字の色か背景の色を替えた DC、測っていない見え方、前置きの & か制御文字のある文字、描けないフォントなら `End`
/// - 後: 絵と文字を描いた @test(sake::guests ctlpaint::the_default_host_matches_windows) @test(sake::guests bootdlg::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 絵を描いた後で文字を描く途中で止まる
///
/// 篩型で絞らない: ブラシのハンドルはどの値でも (比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Hgdi, u32) -> Result<(), End>)]
pub(in crate::win::user32) fn draw(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, dc: Hgdi, brush: u32) -> Result<(), End> {
    // 親の手続きがコントロールを壊したなら、描くものが無い。
    let Some(window) = ctx.dll().window(hwnd.0) else { return Ok(()) };
    let Role::Control(Control { kind, pressed, font }) = &window.role else { return Err(state("コントロールでないウィンドウを描く")) };
    let shape = shape(kind, window.style).ok_or(unsupported(API, User32Case::VisibleControlRepaint))?;
    let (pressed, font, text, thread) = (*pressed, *font, window.text.clone(), window.thread);
    let (width, height) = window.client.size();
    let focus = ctx.dll().queues.get(&thread).is_some_and(|queue| queue.focus == Some(hwnd));
    if brush != super::super::needs::system_brush(ctx, Color::Face.index()) {
        return Err(unsupported(API, User32Case::ControlColorBrush));
    }
    if super::super::needs::dc_colors(ctx, dc) != Some((system_color(Color::Text.index()), system_color(Color::Face.index()))) {
        return Err(unsupported(API, User32Case::ControlColorChanged));
    }
    if text.iter().any(|byte| byte.is_ascii_control() || *byte == b'&') {
        return Err(unsupported(API, User32Case::ControlTextMarks));
    }
    super::super::needs::select_font(ctx, dc, font);
    let units = crate::win::kernel32::codepage::wide(&text, ctx.core().code_page).ok_or(unsupported(API, User32Case::ControlTextMarks))?;
    let line = if units.is_empty() { None } else { Some(super::super::needs::text_line(ctx, API, dc, &units)?) };
    let extent = line.as_ref().map_or((0, 0), |line| (line.width, line.height));
    let digit = if units.is_empty() { 0 } else { super::super::needs::text_line(ctx, API, dc, &[u16::from(b'0')])?.width };
    let look = Look { shape, width: width.cast_signed(), height: height.cast_signed(), text: extent, digit, pressed, focus };
    look.measured().map_err(|case| unsupported(API, case))?;
    let palette = |color: Color| Rgb::from_colorref(system_color(color.index())).unwrap_or(Rgb { red: 0, green: 0, blue: 0 });
    let mut rows = Vec::new();
    for y in 0..look.height {
        let mut row = Vec::new();
        for x in 0..look.width {
            row.push(palette(look.pixel(x, y)));
        }
        rows.push(row);
    }
    super::super::needs::plot(ctx, API, dc, &rows)?;
    if let Some(line) = line {
        super::super::needs::put_line(ctx, API, dc, look.text_at(), &line, palette(Color::Text))?;
    }
    let (user, _, env) = ctx.parts();
    super::super::paint::present(user, env, hwnd);
    Ok(())
}
