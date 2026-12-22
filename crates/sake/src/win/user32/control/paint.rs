//! コントロールを描く: 親へ WM_CTLCOLOR* を送り、返ったブラシと DC の色で絵 ([`super::look`]) を置く。
//!
//! Windows 実機 (guest/bootdlg.golden・guest/ctlpaint.golden・guest/dxmenu.golden):
//! - Static とチェックボックスと組の枠は WM_CTLCOLORSTATIC、押しボタンは WM_CTLCOLORBTN、コンボボックスと中の Edit は
//!   WM_CTLCOLOREDIT を、wParam に自分の DC、lParam に自分を入れて親へ送る。使えない (WS_DISABLED) コンボボックスと Edit は
//!   WM_CTLCOLORSTATIC。中の Edit は背景と文字の二度送る。親の既定の処理は COLOR_WINDOW か COLOR_3DFACE のブラシを返す。
//! - 更新の領域を描く WM_PAINT は、送る前の最後のエラーを変えず、終わりに 0 にする。その場で描き直すもの (印・押した形・フォーカス) は
//!   チェックボックスなら最後のエラーを変えず、押しボタンなら描いた後で 0 にする。
//! - 親へ送るとき、Static の DC は WM_SETFONT のフォントを選んであり、ボタンの DC はまだシステムのフォント (ボタンは答えの後で選ぶ)。

use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::gdi32::Hgdi;
use crate::win::gdi32::colorref::ColorRef;
use crate::win::gdi32::look::TextSize;
use crate::win::gdi32::surface::Region;
use crate::win::user32::User;
use crate::win::{Reply, state};
use super::super::defproc::{WM_ERASEBKGND, WM_CTLCOLORBTN, WM_CTLCOLOREDIT, WM_CTLCOLORSTATIC};
use super::super::dialog::own_class::color_of;
use super::super::family::{self, Family};
use super::super::needs;
use super::super::seq::{self, Check, Done, Effect, Param, Send, Step};
use super::super::syscolor::{Color, rgb, system_color};
use super::super::{Hwnd, Role, Window};
use super::look::{self, Align, Label, Look, Paints, Shown};
use super::{Control, Kind, SS_CENTER, SS_NOPREFIX, SS_RIGHT, SS_TYPEMASK};

/// 絵を描く処理の名前 (止めたときの文)。
const API: &str = "コントロールの描画";

/// 一つの WM_CTLCOLOR* の答えで描く部分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// コントロールの全体。
    Whole,
    /// Edit の背景。
    Back,
    /// Edit の文字。
    Text,
}

/// コントロール `hwnd` と、その状態。
///
/// # 契約
/// - 拒む: コントロールでなければ内部の不変条件の違反
/// - 後: ウィンドウとコントロールの状態
/// - 失敗: 何も変えない
pub(super) fn control(user: &User, hwnd: Hwnd) -> Result<(&Window, &Control), End> {
    let window = user.window(hwnd.0).ok_or(state("描くコントロールが無い"))?;
    match &window.role {
        Role::Control(control) => Ok((window, control)),
        Role::Guest | Role::Dialog(_) | Role::Screen => Err(state("描くウィンドウがコントロールでない")),
    }
}

/// 種類 `kind` (様式 `style`) のコントロールの色の問いの番号と、問いごとに描く部分。
///
/// # 契約
/// - 拒む: 絵を測っていない種類なら `VisibleControlRepaint`、WS_DISABLED の絵を測っていない種類なら `DisabledControlPaint`、コンボボックスの外か複数行の Edit なら `UnmeasuredControlFace`
/// - 後: モジュールの説明の番号と部分 @test(sake::guests dxmenu::the_default_host_matches_windows) @test(sake::guests ctlpaint::the_default_host_matches_windows)
///
/// 篩型で絞らない: 様式はどの値でも (分けるだけ)
#[flux_rs::spec(fn(&Kind, u32) -> Result<(u32, &[Part]), User32Case>)]
const fn asks(kind: &Kind, style: u32) -> Result<(u32, &'static [Part]), User32Case> {
    let disabled = style & family::WS_DISABLED != 0;
    let field = if disabled { WM_CTLCOLORSTATIC } else { WM_CTLCOLOREDIT };
    match kind {
        Kind::PushButton { .. } | Kind::GroupBox | Kind::TextStatic if disabled => Err(User32Case::DisabledControlPaint),
        Kind::PushButton { .. } => Ok((WM_CTLCOLORBTN, &[Part::Whole])),
        Kind::CheckBox { .. } | Kind::GroupBox | Kind::TextStatic => Ok((WM_CTLCOLORSTATIC, &[Part::Whole])),
        Kind::ComboBox { .. } => Ok((field, &[Part::Whole])),
        Kind::Edit { in_combo, multiline } => if *in_combo && !*multiline { Ok((field, &[Part::Back, Part::Text])) } else { Err(User32Case::UnmeasuredControlFace) },
        Kind::ImageStatic { .. } | Kind::EtchedStatic { .. } | Kind::FrameStatic | Kind::Progress { .. } | Kind::RichEdit { .. } => Err(User32Case::VisibleControlRepaint),
    }
}

/// コントロール `hwnd` を描くために親へ色を問う段。`update` なら更新の領域だけを描き、他はクライアントの全体を描く。
///
/// # 契約
/// - 拒む: [`asks`] の拒むもの、トップレベルのウィンドウなら `End`
/// - 後: 問いごとの、親への WM_CTLCOLOR* (戻ったら [`draw`]) @test(sake::guests ctlpaint::the_default_host_matches_windows) @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 失敗: 何も変えない
pub(super) fn color_steps(user: &User, hwnd: Hwnd, update: bool) -> Result<Vec<Step>, End> {
    let (window, state) = control(user, hwnd)?;
    let Family::Child { parent, .. } = window.family else {
        return Err(unsupported(API, User32Case::TopLevelControlPaint));
    };
    let (message, parts) = asks(&state.kind, window.style).map_err(|case| unsupported(API, case))?;
    let ask = |part| Step::Send(Send { hwnd: parent, message, wparam: Param::ControlDc { control: hwnd, update }, lparam: Param::Value(hwnd.0), check: Check::Control { control: hwnd, part } });
    let mut steps = Vec::new();
    for part in parts {
        steps.push(ask(*part));
    }
    Ok(steps)
}

/// コントロールの WM_PAINT: 更新の領域を描き、終わりに最後のエラーを 0 にする (Windows 実機 guest/bootdlg.golden の update)。
///
/// # 契約
/// - 拒む: [`color_steps`] の拒むもの
/// - 後: 消去の求めの残るボタンなら自分への WM_ERASEBKGND の段 (guest/dlgspy.golden)、色を問うて描く段、更新の領域を空にする段、最後のエラーを 0 にする段の列を始めて 0 @test(sake::guests bootdlg::the_default_host_matches_windows) @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始めた後で止まる
pub(super) fn paint_message(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Reply, End> {
    let thread = ctx.at().thread;
    let (window, state) = control(ctx.dll(), hwnd)?;
    let erases = window.erase && matches!(state.kind, Kind::PushButton { .. } | Kind::CheckBox { .. });
    let erase = Send { hwnd, message: WM_ERASEBKGND, wparam: Param::Dc, lparam: Param::Value(0), check: Check::Erase(hwnd) };
    let mut steps = if erases { vec![Step::Send(erase)] } else { Vec::new() };
    steps.extend(color_steps(ctx.dll(), hwnd, true)?);
    steps.push(Step::Effect(Effect::Validate(hwnd)));
    steps.push(Step::Succeed);
    seq::run(ctx, thread, steps, Done::Value(0))
}

/// コントロール `hwnd` の全体をその場で描き直す段。見えていなければ無い。
///
/// # 契約
/// - 拒む: [`color_steps`] の拒むもの
/// - 後: 見えていれば色を問うて描く段 (押しボタンは最後のエラーを 0 にする段も。更新の領域は残る)、他は空 @test(sake::guests ctlpaint::the_default_host_matches_windows)
/// - 失敗: 何も変えない
pub(in crate::win::user32) fn repaint_steps(user: &User, hwnd: Hwnd) -> Result<Vec<Step>, End> {
    if !family::shown(user, hwnd) {
        return Ok(Vec::new());
    }
    let mut steps = color_steps(user, hwnd, false)?;
    if matches!(control(user, hwnd)?.1.kind, Kind::PushButton { .. }) {
        steps.push(Step::Succeed);
    }
    Ok(steps)
}

/// コントロール `hwnd` の DC。`update` なら更新の領域だけに描く。
///
/// # 契約
/// - 拒む: コントロールが無ければ内部の不変条件の違反。DC を作れなければ `Limit(Objects)`
/// - 後: 新しい DC (ボタンの他は WM_SETFONT のフォントを選ぶ)。`update` なら消去の求めは済む @test(sake::guests ctlpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 消去の求めを消した後で DC を作れずに止まる
pub(in crate::win::user32) fn control_dc(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, update: bool) -> Result<Hgdi, End> {
    let whole = Region::rect(seq::window_bounds(ctx, hwnd)?);
    let (window, state) = control(ctx.dll(), hwnd)?;
    let font = match state.kind {
        Kind::PushButton { .. } | Kind::CheckBox { .. } | Kind::GroupBox => 0,
        Kind::TextStatic | Kind::ImageStatic { .. } | Kind::EtchedStatic { .. } | Kind::FrameStatic | Kind::Edit { .. } | Kind::ComboBox { .. } | Kind::Progress { .. } | Kind::RichEdit { .. } => state.font,
    };
    let system = if update { Region::clone(&window.update) } else { whole };
    if update && let Some(window) = ctx.dll_mut().windows.get_mut(&hwnd) {
        window.erase = false;
    }
    let dc = needs::window_dc(ctx, hwnd, Some(system))?;
    needs::select_font(ctx, dc, font);
    Ok(dc)
}

/// 文字の無い絵。
const BLANK: Label = Label { text: Vec::new(), size: TextSize { width: 0, height: 0, ascent: 0 }, underline: None };

/// 描く文字と寸法。
///
/// # 契約
/// - 拒む: 制御文字のある文字なら `ControlTextMarks`、大きさ `room` に収まらない文字なら `ControlTextLargerThanControl`、寸法を引けなければ `End`
/// - 後: `prefix` なら & を解いた文字と、その寸法と、下線の位置。空の文字は測らずに [`BLANK`] @test(sake::guests dxmenu::the_default_host_matches_windows) @test(sake::guests paintkids::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (写して測るだけ)
#[flux_rs::spec(fn(&Ctx<User>, Hgdi, &[u8], bool, (i64, i64)) -> Result<Label, End>)]
fn label(ctx: &Ctx<'_, '_, User>, dc: Hgdi, text: &[u8], prefix: bool, room: (i64, i64)) -> Result<Label, End> {
    if text.iter().any(u8::is_ascii_control) {
        return Err(unsupported(API, User32Case::ControlTextMarks));
    }
    let code_page = ctx.core().code_page;
    let found = if prefix { look::mnemonic(text, |byte| match code_page {
        crate::run::CodePage::Western => false,
        crate::run::CodePage::Japanese => crate::win::kernel32::codepage::cp932::is_lead(byte),
    }) } else { look::Mnemonic { text: text.to_vec(), marked: None } };
    // 空の文字は測らない: 選んだフォントが描けないフォントでも、Windows は空のコントロールを描く (Windows 実機 guest/paintkids.golden)。
    if found.text.is_empty() {
        return Ok(BLANK);
    }
    let size = needs::text_size(ctx, dc, &found.text)?;
    if size.width > room.0 || (size.width > 0 && size.height > room.1) {
        return Err(unsupported(API, User32Case::ControlTextLargerThanControl));
    }
    let underline = match found.marked {
        Some((from, to)) => {
            let before = found.text.get(..from).ok_or(state("下線の文字の位置"))?;
            let letter = found.text.get(from..to).ok_or(state("下線の文字の位置"))?;
            Some((needs::text_size(ctx, dc, before)?.width, needs::text_size(ctx, dc, letter)?.width))
        }
        None => None,
    };
    Ok(Label { text: found.text, size, underline })
}

/// 親の答え `brush` を受けて、コントロール `hwnd` の部分 `part` を DC `dc` に描き、画面へ見せる (壊れていれば何もしない)。
///
/// # 契約
/// - 拒む: 既定のブラシでない答え、文字の色か背景の色を替えた DC、測っていない見え方、制御文字のある文字、収まらない文字、描けないフォントなら `End`
/// - 後: [`look::ops`] の絵を描いた @test(sake::guests ctlpaint::the_default_host_matches_windows) @test(sake::guests bootdlg::the_default_host_matches_windows) @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 絵の途中で止まる
///
/// 篩型で絞らない: ブラシのハンドルはどの値でも (比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Part, Hgdi, u32) -> Result<(), End>)]
pub(in crate::win::user32) fn draw(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, part: Part, dc: Hgdi, brush: u32) -> Result<(), End> {
    // 親の手続きがコントロールを壊したなら、描くものが無い。
    if ctx.dll().window(hwnd.0).is_none() {
        return Ok(());
    }
    let (window, control) = control(ctx.dll(), hwnd)?;
    let (kind, pressed, font, words, style) = (control.kind.clone(), control.pressed, control.font, window.text.clone(), window.style);
    let words = crate::win::kernel32::codepage::ansi(words.units(), ctx.core().code_page).ok_or(unsupported(API, User32Case::ControlTextMarks))?;
    let (width, height) = window.client.size();
    let focused = ctx.dll().queues.get(&window.thread).is_some_and(|queue| queue.focus == Some(hwnd));
    let refuse = |case| unsupported(API, case);
    let (message, _) = asks(&kind, style).map_err(refuse)?;
    let back = color_of(message).ok_or(state("コントロールの色の問い"))?;
    if brush != needs::system_brush(ctx, back.index()) {
        return Err(refuse(User32Case::ControlColorBrush));
    }
    if needs::dc_colors(ctx, dc) != Some([Color::WindowText, back].map(|color| ColorRef::of(system_color(color.index()))).into()) {
        return Err(refuse(User32Case::ControlColorChanged));
    }
    needs::select_font(ctx, dc, font);
    let enabled = style & family::WS_DISABLED == 0;
    let room = (i64::from(width), i64::from(height));
    if focused && matches!(kind, Kind::ComboBox { .. } | Kind::Edit { .. }) {
        return Err(refuse(User32Case::UnmeasuredControlFace));
    }
    let (look, label) = match kind {
        Kind::PushButton { default } => (Look::Push { default, pressed, focused }, label(ctx, dc, &words, true, (room.0, room.1.saturating_sub(1)))?),
        Kind::CheckBox { checked, .. } => {
            if room.1 < look::BOX || (focused && words.is_empty()) {
                return Err(refuse(User32Case::UnmeasuredControlFace));
            }
            let left = if words.is_empty() { 0 } else { look::check_text(needs::text_size(ctx, dc, b"0")?.width) };
            let across = room.0.saturating_sub(left).saturating_sub(i64::from(focused));
            (Look::Check { shown: Shown { checked: Some(checked), pressed, focused }, enabled, left }, label(ctx, dc, &words, true, (across, room.1.saturating_sub(1)))?)
        }
        Kind::GroupBox => (Look::Group, label(ctx, dc, &words, true, (room.0.saturating_sub(look::GROUP_TEXT), room.1))?),
        Kind::TextStatic => {
            let align = match style & SS_TYPEMASK {
                SS_CENTER => Align::Center,
                SS_RIGHT => Align::Right,
                _ => Align::Left,
            };
            (Look::Text(align), label(ctx, dc, &words, style & SS_NOPREFIX == 0, room)?)
        }
        Kind::ComboBox { .. } => (Look::Combo { enabled, arrow: look::arrow_of(height).ok_or(refuse(User32Case::UnmeasuredControlFace))? }, BLANK),
        Kind::Edit { .. } => match part {
            Part::Whole | Part::Back => (Look::EditBack, BLANK),
            Part::Text => {
                let margin = needs::edit_margin(ctx, Hgdi(font)).map_err(|error| refuse(super::super::dialog::font_case(error)))?;
                let left = i64::from(margin);
                (Look::EditText { enabled, left }, label(ctx, dc, &words, false, (room.0.saturating_sub(left), room.1))?)
            }
        },
        Kind::ImageStatic { .. } | Kind::EtchedStatic { .. } | Kind::FrameStatic | Kind::Progress { .. } | Kind::RichEdit { .. } => return Err(refuse(User32Case::UnmeasuredControlFace)),
    };
    let ops = look::ops(look, (width, height), &label, Paints { brush: Hgdi(brush), text: rgb(Color::WindowText) });
    needs::draw_look(ctx, dc, &ops)?;
    let (user, _, env) = ctx.parts();
    super::super::paint::present(user, env, hwnd);
    Ok(())
}
