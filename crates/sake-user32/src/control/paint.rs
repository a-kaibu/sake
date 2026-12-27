//! コントロールを描く: 親へ WM_CTLCOLOR* を送り、返ったブラシと DC の色で絵 ([`super::look`]) を置く。
//!
//! Windows 実機 (guest/bootdlg.golden・guest/ctlpaint.golden・guest/dxmenu.golden):
//! - Static とチェックボックスと組の枠は WM_CTLCOLORSTATIC、押しボタンは WM_CTLCOLORBTN、コンボボックスと中の Edit は
//!   WM_CTLCOLOREDIT を、wParam に自分の DC、lParam に自分を入れて親へ送る。使えない (WS_DISABLED) コンボボックスと Edit は
//!   WM_CTLCOLORSTATIC。中の Edit は背景と文字の二度送る。親の既定の処理は COLOR_WINDOW か COLOR_3DFACE のブラシを返す。
//! - 更新の領域を描く WM_PAINT は、送る前の最後のエラーを変えず、終わりに 0 にする。その場で描き直すもの (印・押した形・フォーカス) は
//!   チェックボックスなら最後のエラーを変えず、押しボタンなら描いた後で 0 にする。
//! - 親へ送るとき、Static の DC は WM_SETFONT のフォントを選んであり、ボタンの DC はまだシステムのフォント (ボタンは答えの後で選ぶ)。

use super::look::Reach;
use sake_geom::Size;
use sake_save::Save;
use sake::end::End;
use sake::win::api::unsupported;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_gdi32::Hgdi;
use sake_gdi32::colorref::ColorRef;
use sake_gdi32::look::TextSize;
use sake_gdi32::surface::Region;
use crate::User;
use sake::win::{Reply, state};
use super::super::defproc::{WM_ERASEBKGND, WM_CTLCOLORBTN, WM_CTLCOLOREDIT, WM_CTLCOLORSTATIC};
use super::super::dialog::own_class::color_of;
use super::super::family::{self, Family};
use super::super::needs;
use super::super::drawtext::wrapped_rows;
use sake::run::CodePage;
use sake_num::{Absent, OrAbsent};
use super::super::seq::{self, Check, Done, Effect, Param, Send, Step};
use super::super::syscolor::{Color, rgb, system_color};
use super::super::{Hwnd, Role, Window};
use super::look::{self, Align, Label, Look, Paints, Shown};
use super::{Control, Kind, PBS_SMOOTH, SS_CENTER, SS_NOPREFIX, SS_RIGHT, SS_TYPEMASK};
use sake_user32_core::frames::{Painted, Shade, painted};

/// 絵を描く処理の名前 (止めたときの文)。
const API: &str = "コントロールの描画";

/// 一つの WM_CTLCOLOR* の答えで描く部分。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Part {
    /// コントロールの全体。
    #[save(1)]
    Whole,
    /// Edit の背景。
    #[save(2)]
    Back,
    /// Edit の文字。
    #[save(3)]
    Text,
    /// Edit の背景と文字 (選択を解いた描き直し)。
    #[save(4)]
    Line,
}

/// コントロール `hwnd` と、その状態。
pub(crate) fn control(user: &User, hwnd: Hwnd) -> Result<(&Window, &Control), End> {
    let window = user.window(hwnd.0).ok_or(state("描くコントロールが無い"))?;
    match &window.role {
        Role::Control(control) => Ok((window, control)),
        Role::Guest | Role::Derived(_) | Role::Dialog(_) | Role::Screen => Err(state("描くウィンドウがコントロールでない")),
    }
}

/// 種類 `kind`・様式 `style`・拡張の様式 `ex_style` のコントロールは、コンボボックスの外の、絵と入力を測った一行の Edit か
/// (縁が無く、ES_AUTOHSCROLL の他の ES_* が無い。Windows 実機 guest/editline.golden)。
///
/// # 契約
/// - 後: 上の Edit なら真 @test(sake::guests editline::the_default_host_matches_windows)
pub(crate) const fn plain_edit(kind: &Kind, style: u32, ex_style: u32) -> bool {
    matches!(kind, Kind::Edit { multiline: false, in_combo: false, .. }) && style & 0xFFFF & !super::ES_AUTOHSCROLL == 0 && ex_style & (super::WS_EX_CLIENTEDGE | super::WS_EX_STATICEDGE) == 0
}

/// 種類 `kind` (様式 `style`) のコントロールの色の問いの番号と、問いごとに描く部分。
///
/// # 契約
/// - 拒む: 絵を測っていない種類なら `VisibleControlRepaint`、WS_DISABLED の絵を測っていない種類なら `DisabledControlPaint`、複数行の Edit か、コンボボックスの外の [`plain_edit`] でない Edit なら `UnmeasuredControlFace`
/// - 後: モジュールの説明の番号と部分 @test(sake::guests dxmenu::the_default_host_matches_windows) @test(sake::guests ctlpaint::the_default_host_matches_windows)
const fn asks(kind: &Kind, style: u32, ex_style: u32) -> Result<(u32, &'static [Part]), User32Case> {
    let disabled = style & family::WS_DISABLED != 0;
    let field = if disabled { WM_CTLCOLORSTATIC } else { WM_CTLCOLOREDIT };
    match kind {
        Kind::GroupBox | Kind::TextStatic | Kind::MessageText if disabled => Err(User32Case::DisabledControlPaint),
        Kind::PushButton { .. } => Ok((WM_CTLCOLORBTN, &[Part::Whole])),
        Kind::CheckBox { .. } | Kind::GroupBox | Kind::TextStatic | Kind::MessageText | Kind::ImageStatic { .. } | Kind::EtchedStatic { .. } => Ok((WM_CTLCOLORSTATIC, &[Part::Whole])),
        Kind::ComboBox { .. } => Ok((field, &[Part::Whole])),
        Kind::Edit { in_combo, multiline, .. } => if (*in_combo && !*multiline) || plain_edit(kind, style, ex_style) { Ok((field, &[Part::Back, Part::Text])) } else { Err(User32Case::UnmeasuredControlFace) },
        Kind::Progress { .. } | Kind::ThemedProgress { .. } | Kind::RichEdit { .. } => Ok((WM_CTLCOLORSTATIC, &[])),
        Kind::FrameStatic if framed(style).is_some() => Ok((WM_CTLCOLORSTATIC, &[Part::Whole])),
        Kind::FrameStatic => Err(User32Case::VisibleControlRepaint),
    }
}

/// 濃さ `shade` の色。
///
/// # 契約
/// - 後: 黒は三次元の濃い影、灰は影、白はウィンドウの色 (Windows 実機 guest/ctlframe.golden) @test(sake::guests ctlframe::the_default_host_matches_windows)
const fn shaded(shade: Shade) -> Color {
    match shade {
        Shade::Black => Color::DarkShadow3d,
        Shade::Gray => Color::Shadow3d,
        Shade::White => Color::Window,
    }
}

/// 矩形か枠の固定文の様式 `style` の描き方。SS_ETCHEDFRAME は `None`。
///
/// # 契約
/// - 後: 黒は三次元の濃い影、灰は影、白はウィンドウの色 (Windows 実機 guest/ctlframe.golden) @test(sake::guests ctlframe::the_default_host_matches_windows)
const fn framed(style: u32) -> Option<Look> {
    match painted(style) {
        Some(Painted::Rect(shade)) => Some(Look::Filled(shaded(shade))),
        Some(Painted::Frame(shade)) => Some(Look::Outlined(shaded(shade))),
        None => None,
    }
}

/// コントロール `hwnd` を描くために親へ色を問う段。`update` なら更新の領域だけを描き、他はクライアントの全体を描く。
///
/// # 契約
/// - 拒む: [`asks`] の拒むもの、トップレベルのウィンドウなら `End`
/// - 後: 問いごとの、親への WM_CTLCOLOR* (戻ったら [`draw`]) @test(sake::guests ctlpaint::the_default_host_matches_windows) @test(sake::guests dxmenu::the_default_host_matches_windows)
pub(super) fn color_steps(user: &User, hwnd: Hwnd, update: bool) -> Result<Vec<Step>, End> {
    let (window, state) = control(user, hwnd)?;
    let Family::Child { parent, .. } = window.family else {
        return Err(unsupported(API, User32Case::TopLevelControlPaint));
    };
    let (message, parts) = asks(&state.kind, window.style, window.ex_style).map_err(|case| unsupported(API, case))?;
    let mut steps = Vec::new();
    for part in parts {
        steps.push(ask(parent, hwnd, message, update, *part));
    }
    if matches!(state.kind, Kind::EtchedStatic { .. } | Kind::Progress { .. } | Kind::ThemedProgress { .. } | Kind::RichEdit { .. }) {
        steps.push(Step::Quiet(hwnd));
    }
    Ok(steps)
}

/// コントロール `hwnd` の部分 `part` の色を親 `parent` へ `message` で問い、答えで描く段。
///
/// # 契約
/// - 後: コントロールの DC とハンドルを渡す `message` (戻ったら [`draw`]) @test(sake::guests ctlpaint::the_default_host_matches_windows)
const fn ask(parent: Hwnd, hwnd: Hwnd, message: u32, update: bool, part: Part) -> Step {
    Step::Send(Send { hwnd: parent, message, wparam: Param::ControlDc { control: hwnd, update }, lparam: Param::Value(hwnd.0), check: Check::Control { control: hwnd, part } })
}

/// 見える Edit `edit` を、選択を解いた後に描き直す段 (背景と文字を一度の問いで描く)。
///
/// # 契約
/// - 拒む: 親が無ければ内部の不変条件の違反
/// - 後: 親への WM_CTLCOLOREDIT 一つ @test(sake::guests dlgstart::the_default_host_matches_windows)
pub(super) fn line_steps(user: &User, edit: Hwnd) -> Result<Vec<Step>, End> {
    let parent = user.parent_of(edit).ok_or(state("描く Edit の親が無い"))?;
    Ok(vec![ask(parent, edit, WM_CTLCOLOREDIT, false, Part::Line)])
}

/// 親に色を問わずに描く部分: 縁 (刻んだ線・進み具合の棒・RICHEDIT) と、進み具合の棒と RICHEDIT の中を描き、画面へ見せる (壊れていれば何もしない)。
///
/// # 契約
/// - 拒む: 滑らか (PBS_SMOOTH) でない棒なら `UnmeasuredControlFace`、DC を作れないか描けなければ `End`
/// - 後: 縁を親の DC に、棒の中を自分の DC に描いた @test(sake::guests dlgstart::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 縁を描いた後で止まる
pub(crate) fn quiet(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<(), End> {
    let Some(window) = ctx.dll().window(hwnd.0) else { return Ok(()) };
    let (rect, size, smooth) = (window.window, window.client().size(), window.style & PBS_SMOOTH != 0);
    let kind = control(ctx.dll(), hwnd)?.1.kind.clone();
    // 版 6 の棒は親に縁を描かず、枠ごと自分の DC に描く。
    if let Kind::ThemedProgress { bar } = kind {
        let dc = control_dc(ctx, hwnd, false)?;
        crate::derived::progress::draw(ctx, hwnd, *bar, dc)?;
        needs::discard_dc(ctx, dc);
        super::super::needs::present(ctx, hwnd);
        return Ok(());
    }
    if matches!(kind, Kind::Progress { .. }) && !smooth {
        return Err(unsupported(API, User32Case::UnmeasuredControlFace));
    }
    let edges = if matches!(kind, Kind::RichEdit { .. }) { look::rich_frame } else { look::static_edge };
    let parent = ctx.dll().parent_of(hwnd).ok_or(state("描くコントロールの親が無い"))?;
    let client = ctx.dll().window(parent.0).ok_or(state("コントロールの親が無い"))?.client();
    let whole = Region::rect(seq::window_bounds(ctx, parent)?);
    let dc = needs::window_dc(ctx, parent, Some(whole))?;
    needs::draw_look(ctx, dc, &edges(super::super::uncover::local(rect, (client.left, client.top))))?;
    needs::discard_dc(ctx, dc);
    match kind {
        Kind::Progress { low, high, pos } => {
            let dc = control_dc(ctx, hwnd, false)?;
            let room = size.0.saturating_sub(2);
            needs::draw_look(ctx, dc, &look::progress_ops(Size { width: size.0, height: size.1 }, look::progress_length(room, Reach { low, high, pos })))?;
            needs::discard_dc(ctx, dc);
        }
        Kind::RichEdit { .. } => {
            super::super::richedit::text::paint(ctx, hwnd)?;
            super::caret::covered(ctx.dll_mut(), hwnd);
            super::caret::light(ctx, hwnd)?;
        }
        Kind::MessageText | Kind::TextStatic | Kind::ImageStatic { .. } | Kind::EtchedStatic { .. } | Kind::FrameStatic | Kind::PushButton { .. } | Kind::CheckBox { .. } | Kind::GroupBox | Kind::Edit { .. } | Kind::ComboBox { .. } | Kind::ThemedProgress { .. } => {}
    }
    super::super::needs::present(ctx, hwnd);
    Ok(())
}

/// コントロールの WM_PAINT: 更新の領域を描き、終わりに最後のエラーを 0 にする (Windows 実機 guest/bootdlg.golden の update)。外の一行の Edit は
/// 0 にせず、キャレットを持たなければ描く前に ERROR_ACCESS_DENIED にする (guest/editline.golden)。
///
/// # 契約
/// - 拒む: [`color_steps`] の拒むもの
/// - 後: 消去の求めの残るボタンなら自分への WM_ERASEBKGND の段 (guest/dlgspy.golden)、色を問うて描く段、更新の領域を空にする段、最後のエラーを 0 にする段の列を始めて 0 @test(sake::guests bootdlg::the_default_host_matches_windows) @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 列を始めた後で止まる
pub(crate) fn paint_message(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Reply, End> {
    let thread = ctx.at().thread;
    let (window, state) = control(ctx.dll(), hwnd)?;
    let (state_kind, style, ex_style) = (state.kind.clone(), window.style, window.ex_style);
    let erases = window.erase && matches!(state.kind, Kind::PushButton { .. } | Kind::CheckBox { .. });
    let erase = Send { hwnd, message: WM_ERASEBKGND, wparam: Param::Dc, lparam: Param::Value(0), check: Check::Erase(hwnd) };
    let mut steps: Vec<Step> = crate::child::unframed_step(ctx, hwnd)?.into_iter().collect();
    steps.extend(erases.then_some(Step::Send(erase)));
    steps.extend(color_steps(ctx.dll(), hwnd, true)?);
    steps.push(Step::Effect(Effect::Validate(hwnd)));
    if plain_edit(&state_kind, style, ex_style) {
        // 外の Edit は、描く前に HideCaret を呼び、持たないキャレットなら ERROR_ACCESS_DENIED が残る (Windows 実機 guest/editline.golden)。
        if !super::caret::holds(ctx.dll(), thread, hwnd) {
            steps.insert(0, Step::Error(WinError::ACCESS_DENIED));
        }
    } else {
        steps.push(Step::Succeed);
    }
    seq::run(ctx, thread, steps, Done::Value(0))
}

/// コントロール `hwnd` の全体をその場で描き直す段。見えていなければ無い。
///
/// # 契約
/// - 拒む: [`color_steps`] の拒むもの
/// - 後: 見えていれば色を問うて描く段 (押しボタンは最後のエラーを 0 にする段も。更新の領域は残る)、他は空 @test(sake::guests ctlpaint::the_default_host_matches_windows)
pub(crate) fn repaint_steps(user: &User, hwnd: Hwnd) -> Result<Vec<Step>, End> {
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
/// - 失敗: 変えうる ctx — 消去の求めを消した後で DC を作れずに止まる
pub(crate) fn control_dc(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, update: bool) -> Result<Hgdi, End> {
    let (_, state) = control(ctx.dll(), hwnd)?;
    let font = match state.kind {
        Kind::PushButton { .. } | Kind::CheckBox { .. } | Kind::GroupBox => 0,
        Kind::MessageText | Kind::TextStatic | Kind::ImageStatic { .. } | Kind::EtchedStatic { .. } | Kind::FrameStatic | Kind::Edit { .. } | Kind::ComboBox { .. } | Kind::Progress { .. } | Kind::ThemedProgress { .. } | Kind::RichEdit { .. } => state.font,
    };
    selected_dc(ctx, hwnd, update, font)
}

/// 色を親に問う間の、コントロール `hwnd` の部分 `part` の DC。コンボボックスの外の Edit の背景の問いは、まだシステムのフォント
/// (Windows 実機 guest/editline.golden)。
///
/// # 契約
/// - 拒む: [`control_dc`] の拒むもの
/// - 後: 上のフォントの、[`control_dc`] の DC @test(sake::guests editline::the_default_host_matches_windows)
pub(crate) fn asked_dc(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, update: bool, part: Part) -> Result<Hgdi, End> {
    let (window, state) = control(ctx.dll(), hwnd)?;
    if part == Part::Back && plain_edit(&state.kind, window.style, window.ex_style) {
        return selected_dc(ctx, hwnd, update, 0);
    }
    control_dc(ctx, hwnd, update)
}

/// コントロール `hwnd` の、フォント `font` (0 はシステムのまま) を選んだ DC。`update` なら更新の領域だけに描く。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反。DC を作れなければ `Limit(Objects)`
/// - 後: 新しい DC。`update` なら消去の求めは済む @test(sake::guests ctlpaint::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 消去の求めを消した後で DC を作れずに止まる
fn selected_dc(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, update: bool, font: u32) -> Result<Hgdi, End> {
    let whole = Region::rect(seq::window_bounds(ctx, hwnd)?);
    let (window, _) = control(ctx.dll(), hwnd)?;
    let system = if update { Region::clone(&window.update) } else { whole };
    if update && let Some(window) = ctx.dll_mut().windows.get_mut(hwnd) {
        window.erase = false;
    }
    let dc = needs::window_dc(ctx, hwnd, Some(system))?;
    needs::select_font(ctx, dc, font);
    Ok(dc)
}

/// `byte` は ANSI コードページ `code_page` で二バイトの文字の頭のバイトか。
///
/// # 契約
/// - 後: 932 なら頭のバイトの範囲、1252 なら常に偽 @test(sake::wizard wizpaint_matches_japanese_windows)
#[must_use]
#[flux_rs::spec(fn(sake::run::CodePage, u8) -> bool)]
pub(crate) const fn leads(code_page: sake::run::CodePage, byte: u8) -> bool {
    match code_page {
        sake::run::CodePage::Western => false,
        sake::run::CodePage::Japanese => sake::win::kernel32::codepage::cp932::is_lead(byte),
    }
}

/// 文字の無い絵。
const BLANK: Label = Label { text: Vec::new(), size: TextSize { width: 0, height: 0, ascent: 0 }, underline: None };

/// Edit `hwnd` の文字の左と右の余白 (画素)。コンボボックスの中は左の余白だけを測った。
///
/// # 契約
/// - 拒む: Edit でないか、余白を測っていないフォントなら `End`
/// - 後: 外の Edit は、WM_SETFONT の無ければ (0, 0)、他は [`needs::borderless_edit_margins`]。中の Edit は [`needs::edit_margin`] と 0 @test(sake::guests editline::the_default_host_matches_windows) @test(sake::guests dxmenuja::the_default_host_matches_windows)
pub(super) fn margins(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<(i32, i32), End> {
    let (_, state) = control(ctx.dll(), hwnd)?;
    let font = Hgdi(state.font);
    let refuse = |error| unsupported(API, super::super::dialog::font_case(error));
    match state.kind {
        Kind::Edit { in_combo: false, .. } if state.font == 0 => Ok((0, 0)),
        Kind::Edit { in_combo: false, .. } => needs::borderless_edit_margins(ctx, font).map_err(refuse),
        Kind::Edit { in_combo: true, .. } => needs::edit_margin(ctx, font).map(|left| (left, 0)).map_err(refuse),
        Kind::MessageText | Kind::TextStatic | Kind::ImageStatic { .. } | Kind::EtchedStatic { .. } | Kind::FrameStatic | Kind::PushButton { .. } | Kind::CheckBox { .. } | Kind::GroupBox | Kind::ComboBox { .. } | Kind::Progress { .. } | Kind::ThemedProgress { .. } | Kind::RichEdit { .. } => Err(sake::win::state("余白を問うコントロールが Edit でない")),
    }
}

/// `prefix` なら & を次の文字の下線の印にした、描く文字 ([`look::mnemonic`])。
///
/// # 契約
/// - 後: `prefix` でなければ `text` のままで印なし @test(sake::guests dxmenu::the_default_host_matches_windows)
fn shown(text: &[u8], prefix: bool, code_page: CodePage) -> look::Mnemonic {
    if prefix { look::mnemonic(text, |byte| leads(code_page, byte)) } else { look::Mnemonic { text: text.to_vec(), marked: None } }
}

/// 幅 `width` に一行で入らない固定文の、折り返した行 (上端と文字) の並び。一行で入れば `None`。
///
/// # 契約
/// - 拒む: 制御文字か下線の印のある文字なら `ControlTextMarks`、932 の折り返し (測っていない) なら `ControlTextLargerThanControl`、
///   [`wrapped_rows`] の拒むもの
/// - 後: DT_WORDBREAK の折り返しの行 @test(sake::guests ctlwrap::the_default_host_matches_windows)
fn wrapped_labels(ctx: &Ctx<'_, '_, User>, dc: Hgdi, text: &[u8], prefix: bool, width: i64) -> Result<Option<Vec<(i64, Label)>>, End> {
    let code_page = ctx.core().code_page;
    let found = shown(text, prefix, code_page);
    if found.text.is_empty() || needs::text_size(ctx, dc, &found.text)?.width <= width {
        return Ok(None);
    }
    if found.marked.is_some() || found.text.iter().any(u8::is_ascii_control) {
        return Err(unsupported(API, User32Case::ControlTextMarks));
    }
    let too_large = || unsupported(API, User32Case::ControlTextLargerThanControl);
    let wide = match code_page {
        // 1252 は一バイトが一つの単位なので、行の単位の番号がそのままバイトの番号になる。
        CodePage::Western => sake::win::kernel32::codepage::wide(&found.text, code_page).ok_or_else(too_large)?,
        CodePage::Japanese => return Err(too_large()),
    };
    let width = i32::try_from(width).map_err(|_outside| too_large())?;
    let mut rows = Vec::new();
    for row in wrapped_rows(ctx, dc, &wide, width)? {
        let bytes = found.text.get(row.head..).and_then(|rest| rest.get(..row.text.len())).ok_or(state("折り返した行が文字の外"))?;
        // 折り返した所の空白は一つだけ寄せる幅に数えない: 前に残る空白は数える (Windows 実機 guest/ctlwrap.golden の右寄せと中央)。
        let bytes = bytes.strip_suffix(b" ").absent(Absent::NotFound, bytes);
        rows.push((row.top, label(ctx, dc, bytes, false, (i64::MAX, i64::MAX))?));
    }
    Ok(Some(rows))
}

/// 描く文字と寸法。
///
/// # 契約
/// - 拒む: 制御文字のある文字なら `ControlTextMarks`、大きさ `room` に収まらない文字なら `ControlTextLargerThanControl`、寸法を引けなければ `End`
/// - 後: `prefix` なら & を解いた文字と、その寸法と、下線の位置。空の文字は測らずに [`BLANK`] @test(sake::guests dxmenu::the_default_host_matches_windows) @test(sake::guests paintkids::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Ctx<User>, Hgdi, &[u8], bool, (i64, i64)) -> Result<Label, End>)]
pub(crate) fn label(ctx: &Ctx<'_, '_, User>, dc: Hgdi, text: &[u8], prefix: bool, room: (i64, i64)) -> Result<Label, End> {
    if text.iter().any(u8::is_ascii_control) {
        return Err(unsupported(API, User32Case::ControlTextMarks));
    }
    let found = shown(text, prefix, ctx.core().code_page);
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
/// - 拒む: 押しボタンの他の、既定のブラシでない答えと文字の色か背景の色を替えた DC、測っていない見え方、制御文字のある文字、収まらない文字、描けないフォントなら `End`
/// - 後: [`look::ops`] の絵を描いた @test(sake::guests ctlpaint::the_default_host_matches_windows) @test(sake::guests bootdlg::the_default_host_matches_windows) @test(sake::guests dxmenu::the_default_host_matches_windows) @test(sake::guests ctlbrush::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Part, Hgdi, u32) -> Result<(), End>)]
pub(crate) fn draw(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, part: Part, dc: Hgdi, brush: u32) -> Result<(), End> {
    // 親の手続きがコントロールを壊したなら、描くものが無い。
    if ctx.dll().window(hwnd.0).is_none() {
        return Ok(());
    }
    let (window, control) = control(ctx.dll(), hwnd)?;
    let (kind, pressed, font, words, style, ex_style) = (control.kind.clone(), control.pressed, control.font, window.text.clone(), window.style, window.ex_style);
    let units = words.units().len();
    let words = sake::win::kernel32::codepage::ansi(words.units(), ctx.core().code_page).ok_or(unsupported(API, User32Case::ControlTextMarks))?;
    let (width, height) = window.client().size();
    let focused = ctx.dll().queues.get(&window.thread).is_some_and(|queue| queue.focus.hwnd() == Some(hwnd));
    let refuse = |case| unsupported(API, case);
    let (message, _) = asks(&kind, style, ex_style).map_err(refuse)?;
    // MessageBox の本文は、箱が白 (COLOR_WINDOW) を答える。
    let back = if matches!(kind, Kind::MessageText) { Color::Window } else { color_of(message).ok_or(state("コントロールの色の問い"))? };
    // 押しボタンは親の答えるブラシと DC の色を使わず、面と文字をシステムの色で描く (guest/ctlbrush.golden)。
    let push = matches!(kind, Kind::PushButton { .. });
    let face = needs::system_brush(ctx, back.index());
    if !push && brush != face {
        return Err(refuse(User32Case::ControlColorBrush));
    }
    if !push && needs::dc_colors(ctx, dc) != Some([Color::WindowText, back].map(|color| ColorRef::of(system_color(color.index()))).into()) {
        return Err(refuse(User32Case::ControlColorChanged));
    }
    let brush = if push { face } else { brush };
    needs::select_font(ctx, dc, font);
    let enabled = style & family::WS_DISABLED == 0;
    let room = (i64::from(width), i64::from(height));
    let measured = match &kind {
        Kind::ComboBox { .. } => !focused,
        // 外の一行の Edit は、どの選択も測った (Windows 実機 guest/editline.golden)。使えない Edit はフォーカスの無いものだけ。
        Kind::Edit { .. } if plain_edit(&kind, style, ex_style) => enabled || !focused,
        // コンボボックスの中の選択は、フォーカスのある、使える Edit の全体を選んだものだけを測った。
        Kind::Edit { selection, .. } => match selection.ends() {
            (0, 0) => enabled || !focused,
            (from, to) => enabled && focused && (from == to || (from == 0 && u32::try_from(units) == Ok(to))),
        },
        Kind::ImageStatic { image } => *image != 0,
        Kind::PushButton { .. } | Kind::CheckBox { .. } | Kind::GroupBox | Kind::TextStatic | Kind::MessageText | Kind::EtchedStatic { .. } => true,
        Kind::FrameStatic => framed(style).is_some(),
        Kind::Progress { .. } | Kind::ThemedProgress { .. } | Kind::RichEdit { .. } => false,
    };
    if !measured {
        return Err(refuse(User32Case::UnmeasuredControlFace));
    }
    let shown_kind = kind.clone();
    let (look, label) = match kind {
        Kind::PushButton { default } => (Look::Push { default, shown: Shown { checked: None, pressed, focused }, enabled }, label(ctx, dc, &words, true, (room.0, room.1.saturating_sub(1)))?),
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
            let prefix = style & SS_NOPREFIX == 0;
            // 幅に入らない文字は折り返して書く (Windows 実機 guest/ctlwrap.golden)。
            if let Some(rows) = wrapped_labels(ctx, dc, &words, prefix, room.0)? {
                let paints = Paints { brush: Hgdi(brush), text: rgb(Color::WindowText) };
                let whole = sake_gdi32::surface::Area { left: 0, top: 0, right: room.0, bottom: room.1 };
                needs::draw_look(ctx, dc, &look::paragraph(align, whole, &rows, paints))?;
                super::super::needs::present(ctx, hwnd);
                return Ok(());
            }
            (Look::Text(align), label(ctx, dc, &words, prefix, room)?)
        }
        Kind::MessageText => return super::super::msgbox::paint_text(ctx, hwnd, dc, &words, brush),
        Kind::ComboBox { .. } => (Look::Combo { enabled, arrow: look::arrow_of(height).ok_or(refuse(User32Case::UnmeasuredControlFace))? }, BLANK),
        Kind::EtchedStatic { .. } => (Look::Etched, BLANK),
        Kind::ImageStatic { image } => (Look::Image(Hgdi(image)), BLANK),
        Kind::Edit { .. } => match part {
            Part::Whole | Part::Back => (Look::EditBack, BLANK),
            Part::Text | Part::Line => {
                let left = i64::from(margins(ctx, hwnd)?.0);
                (Look::EditText { enabled, left }, label(ctx, dc, &words, false, (room.0.saturating_sub(left), room.1))?)
            }
        },
        Kind::FrameStatic => (framed(style).ok_or(refuse(User32Case::UnmeasuredControlFace))?, BLANK),
        Kind::Progress { .. } | Kind::ThemedProgress { .. } | Kind::RichEdit { .. } => return Err(refuse(User32Case::UnmeasuredControlFace)),
    };
    let paints = Paints { brush: Hgdi(brush), text: rgb(Color::WindowText) };
    if part == Part::Line {
        needs::draw_look(ctx, dc, &look::ops(Look::EditBack, Size { width, height }, &label, paints))?;
    }
    needs::draw_look(ctx, dc, &look::ops(look, Size { width, height }, &label, paints))?;
    if let (Look::EditText { left, .. }, Kind::Edit { selection, .. }) = (look, &shown_kind) {
        let (from, to) = selection.ends();
        // フォーカスの無い Edit は選択を見せない (ES_NOHIDESEL の無い様式だけを測った)。
        if from != to && focused {
            let (from, to) = (sake::guest::host_len(from), sake::guest::host_len(to));
            let before = words.get(..from).ok_or(state("Edit の選択の始めが文字の外"))?;
            let picked = words.get(from..to).ok_or(state("Edit の選択の終わりが文字の外"))?;
            let at = left.saturating_add(needs::text_size(ctx, dc, before)?.width);
            let picked = self::label(ctx, dc, picked, false, (room.0.saturating_sub(at), room.1))?;
            needs::draw_look(ctx, dc, &look::ops(Look::EditChosen { left: at }, Size { width, height }, &picked, paints))?;
        }
    }
    match part {
        // 背景を塗り直すとキャレットも消えている。
        Part::Back => super::caret::covered(ctx.dll_mut(), hwnd),
        Part::Text => super::caret::light(ctx, hwnd)?,
        Part::Line => {
            super::caret::covered(ctx.dll_mut(), hwnd);
            super::caret::light(ctx, hwnd)?;
        }
        Part::Whole => {}
    }
    super::super::needs::present(ctx, hwnd);
    Ok(())
}
